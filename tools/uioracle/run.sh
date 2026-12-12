#!/usr/bin/env sh
# Build uioracle quietly, then run it with the given arguments.
set -e
dir=$(dirname "$0")
dotnet build "$dir/UiOracle.csproj" -c Release -nologo -v q | grep -E " error |rror\(s\)" | grep -v " 0 Error" | sort -u || true
dotnet "$dir/bin/Release/net9.0/uioracle.dll" "$@"
