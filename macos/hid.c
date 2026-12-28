// Stands between SDL and IOKit on macOS.
//
// A gamepad that is opened exclusively sends its input to that one program, also when others were
// already reading it. That is how the original is hidden from games. The system undoes it when the
// program ends, however it ends. But everyone else is cut off, so it has to be SDL's own handle
// that is exclusive, and SDL has no way to ask for that.
//
// This library passes everything on to IOKit and keeps track of the handles SDL opens.
// `scripts/setup.sh` makes SDL load it in place of IOKit.

#include <IOKit/IOKitLib.h>
#include <IOKit/hid/IOHIDLib.h>
#include <dlfcn.h>
#include <pthread.h>
#include <stdbool.h>
#include <string.h>

#define MANY 64
#define REAL(name) ((__typeof__(&name))real(#name))

typedef struct {
    IOHIDDeviceRef device; // retained
    uint64_t id;
    IOOptionBits options;
    // SDL may open a gamepad twice, once only to look at it. This is the one that it listens to.
    bool scheduled;
    bool named;
} Opened;

static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static Opened handles[MANY];
static uint64_t exclusive[MANY];

static void *real(const char *name) {
    static void *iokit;
    if (!iokit) iokit = dlopen("/System/Library/Frameworks/IOKit.framework/IOKit", RTLD_LAZY);
    return dlsym(iokit, name);
}

static uint64_t id_of(IOHIDDeviceRef device) {
    uint64_t id = 0;
    IORegistryEntryGetRegistryEntryID(IOHIDDeviceGetService(device), &id);
    return id;
}

static bool is_wanted(uint64_t id) {
    for (int i = 0; i < MANY; i++)
        if (id && exclusive[i] == id) return true;
    return false;
}

static Opened *find(IOHIDDeviceRef device) {
    for (int i = 0; i < MANY; i++)
        if (handles[i].device == device) return &handles[i];
    return NULL;
}

static void forget(Opened *h) {
    CFRelease(h->device);
    *h = (Opened){0};
}

static bool is_connected(uint64_t id) {
    io_service_t service = IOServiceGetMatchingService(kIOMainPortDefault, IORegistryEntryIDMatching(id));
    if (service) IOObjectRelease(service);
    return service != 0;
}

static Opened *remember(IOHIDDeviceRef device, IOOptionBits options) {
    for (int i = 0; i < MANY; i++)
        if (handles[i].device && handles[i].device != device && !is_connected(handles[i].id)) forget(&handles[i]);
    Opened *h = find(device);
    if (!h && (h = find(NULL))) *h = (Opened){.device = (IOHIDDeviceRef)CFRetain(device), .id = id_of(device), .options = options};
    return h;
}

static IOReturn reopen(Opened *h, IOOptionBits options) {
    if (h->options == options) return kIOReturnSuccess;
    REAL(IOHIDDeviceClose)(h->device, h->options);
    IOReturn result = REAL(IOHIDDeviceOpen)(h->device, options);
    if (result == kIOReturnSuccess) h->options = options;
    else REAL(IOHIDDeviceOpen)(h->device, h->options);
    return result;
}

// Only one handle can be exclusive, so it has to be the one that SDL reads. The others are shared
// first, or they would keep it from getting that.
static bool apply(uint64_t id) {
    Opened *read = NULL;
    for (int i = 0; i < MANY; i++) {
        Opened *h = &handles[i];
        if (h->device && h->id == id && (!read || h->scheduled)) read = h;
    }
    if (!read) return true; // applied once it is opened
    for (int i = 0; i < MANY; i++) {
        Opened *h = &handles[i];
        if (h->device && h->id == id && h != read) reopen(h, kIOHIDOptionsTypeNone);
    }
    return reopen(read, is_wanted(id) ? kIOHIDOptionsTypeSeizeDevice : kIOHIDOptionsTypeNone) == kIOReturnSuccess;
}

// ---- What SDL calls

IOReturn IOHIDDeviceOpen(IOHIDDeviceRef device, IOOptionBits options) {
    pthread_mutex_lock(&lock);
    IOReturn result = REAL(IOHIDDeviceOpen)(device, options);
    if (result == kIOReturnSuccess) {
        Opened *h = remember(device, options);
        if (h) apply(h->id);
    }
    pthread_mutex_unlock(&lock);
    return result;
}

IOReturn IOHIDDeviceClose(IOHIDDeviceRef device, IOOptionBits options) {
    pthread_mutex_lock(&lock);
    Opened *h = find(device);
    IOReturn result = REAL(IOHIDDeviceClose)(device, h ? h->options : options);
    if (h) forget(h);
    pthread_mutex_unlock(&lock);
    return result;
}

void IOHIDDeviceScheduleWithRunLoop(IOHIDDeviceRef device, CFRunLoopRef loop, CFStringRef mode) {
    pthread_mutex_lock(&lock);
    Opened *h = remember(device, kIOHIDOptionsTypeNone);
    if (h) {
        h->scheduled = true;
        apply(h->id);
    }
    pthread_mutex_unlock(&lock);
    REAL(IOHIDDeviceScheduleWithRunLoop)(device, loop, mode);
}

// ---- What the core calls (shared/src/platform/macos/hid.rs)

// Takes a gamepad for this program alone, or shares it again. It holds for handles opened later
// too. False if the system refuses.
bool rs_hid_set_exclusive(uint64_t id, bool on) {
    pthread_mutex_lock(&lock);
    int free = -1;
    for (int i = 0; i < MANY; i++) {
        if (exclusive[i] == id) exclusive[i] = 0;
        if (!exclusive[i]) free = i;
    }
    if (on && free >= 0) exclusive[free] = id;
    bool done = apply(id);
    if (!done && on && free >= 0) exclusive[free] = 0;
    pthread_mutex_unlock(&lock);
    return done;
}

static int number(IOHIDDeviceRef device, CFStringRef key) {
    int value = 0;
    CFTypeRef n = IOHIDDeviceGetProperty(device, key);
    if (n && CFGetTypeID(n) == CFNumberGetTypeID()) CFNumberGetValue(n, kCFNumberIntType, &value);
    return value;
}

// SDL does not tell which device a plain gamepad is. It announces them in the order in which it
// opened them, so this gives the oldest one of the model that was not given before, or 0.
uint64_t rs_hid_next_plain(uint16_t vendor, uint16_t product) {
    Opened *oldest = NULL;
    pthread_mutex_lock(&lock);
    for (int i = 0; i < MANY; i++) {
        Opened *h = &handles[i];
        if (!h->device || h->named || (oldest && h->id > oldest->id)) continue;
        if (number(h->device, CFSTR(kIOHIDVendorIDKey)) != vendor) continue;
        if (number(h->device, CFSTR(kIOHIDProductIDKey)) != product) continue;
        oldest = h;
    }
    uint64_t id = oldest ? oldest->id : 0;
    for (int i = 0; i < MANY; i++)
        if (id && handles[i].id == id) handles[i].named = true;
    pthread_mutex_unlock(&lock);
    return id;
}

// A property of a device as text. False if it has none.
bool rs_hid_property(uint64_t id, const char *key, char *out, size_t size) {
    io_service_t service = IOServiceGetMatchingService(kIOMainPortDefault, IORegistryEntryIDMatching(id));
    if (!service) return false;
    CFStringRef name = CFStringCreateWithCString(NULL, key, kCFStringEncodingUTF8);
    CFTypeRef value = IORegistryEntryCreateCFProperty(service, name, NULL, 0);
    CFRelease(name);
    IOObjectRelease(service);
    if (!value) return false;
    CFStringRef text = CFGetTypeID(value) == CFStringGetTypeID()
        ? CFRetain(value)
        : CFGetTypeID(value) == CFNumberGetTypeID() ? CFStringCreateWithFormat(NULL, NULL, CFSTR("%@"), value) : NULL;
    bool done = text && CFStringGetCString(text, out, (CFIndex)size, kCFStringEncodingUTF8) && out[0];
    if (text) CFRelease(text);
    CFRelease(value);
    return done;
}
