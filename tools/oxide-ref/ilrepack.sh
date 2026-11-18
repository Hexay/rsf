#!/usr/bin/env bash
# ILRepack 2.0.18 (net4x console exe) under CoreCLR; see ILRepack.runtimeconfig.json beside it.
# Off Windows there is no GAC, so Cecil needs the NETFramework reference assemblies as an extra /lib:.
# /noRepackRes: the 'ILRepack.List' resource is BinaryFormatter-serialized, which .NET 9+ removed (names only).
d=$(dirname "$0")
refs=${NUGET_PACKAGES:?}/microsoft.netframework.referenceassemblies
case "$*" in
  */net35/*) lib=$refs.net35/1.0.2/build/.NETFramework/v3.5 ;;
  *) lib=$refs.net48/1.0.2/build/.NETFramework/v4.8 ;;
esac
[ -f "$lib/mscorlib.dll" ] || { echo "ilrepack.sh: no reference assemblies at $lib" >&2; exit 1; }
exec dotnet "$d/ilrepack/tools/ILRepack.exe" /noRepackRes "/lib:$lib" "$@"
