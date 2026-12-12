#!/usr/bin/env sh
# Build tmporacle quietly, then run it with the given arguments (docs/client/UI-PORT.md § TextMeshPro).
set -e
dir=$(dirname "$0")
dotnet build "$dir/tmp/TmpOracle.csproj" -c Release -nologo -v q | grep -E " error |rror\(s\)" | grep -v " 0 Error" | sort -u || true
dotnet "$dir/tmp/bin/Release/net9.0/tmporacle.dll" "$@"
