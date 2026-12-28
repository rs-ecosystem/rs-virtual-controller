#!/bin/sh
# The C# side of the FFI: bindings (BoltFFI) and types (Crux typegen).
. "$(dirname "$0")/env.sh"
rm -rf Windows/generated
mkdir -p Windows/generated
(cd shared && boltffi generate csharp)
cargo run -q -p shared --bin codegen --features codegen -- Windows/generated/Types
rm Windows/generated/Types/*.csproj
