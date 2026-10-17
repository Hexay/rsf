#!/usr/bin/env sh
# Build protoschema quietly, then run it with the given arguments.
set -e
dir=$(dirname "$0")
dotnet build "$dir/ProtoSchema.csproj" -c Release -nologo -v q | grep -E " error |rror\(s\)" | grep -v " 0 Error" || true
"$dir/bin/Release/net9.0/protoschema.exe" "$@"
