"""Shared paths and JVM start for the client IL2CPP Ghidra pipeline (see tools/il2cpp/README.md)."""
import os
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
GHIDRA = REPO / 'out/tools/ghidra/ghidra_12.2_PUBLIC'
DOTNET10 = REPO / 'out/tools/dotnet10'
INSPECTOR = REPO / 'out/tools/il2cppinspector/legacy/Il2CppInspectorRedux.Legacy.CLI-win-x64/Il2CppInspector.exe'
PROJECT_NAME = 'client'
PROGRAM_PATH = '/GameAssembly.dll'


def build_dir(build: str) -> Path:
    return REPO / 'out/il2cpp' / build


def inputs(build: str) -> Path:
    return build_dir(build) / 'ghidra-in'


def project_dir(build: str) -> Path:
    return build_dir(build) / 'ghidra'


def start(heap: str | None = None):
    import pyghidra
    from pyghidra.launcher import HeadlessPyGhidraLauncher

    # Ghidra 12 needs JDK 25; the system JDK is 21.
    jdk = next((REPO / 'out/tools/jdk25').glob('jdk-25*'))
    os.environ['JAVA_HOME'] = str(jdk)
    os.environ['PATH'] = f'{jdk / "bin"}{os.pathsep}{os.environ["PATH"]}'
    launcher = HeadlessPyGhidraLauncher(install_dir=GHIDRA)
    launcher.add_vmargs(f'-Xmx{heap or os.environ.get("IL2CPP_GHIDRA_HEAP", "5g")}')
    launcher.start()
    return pyghidra
