{ pkgs ? import <nixpkgs> {} }:

let
  python = pkgs.python311;
  pythonTools = with pkgs; [
    python311
    python311Packages.pip
    python311Packages.setuptools
    python311Packages.virtualenv
    python311Packages.wheel
  ];
  libs = with pkgs; [
    stdenv.cc.cc
    openssl
    zlib
    libffi
  ];
  devTools = with pkgs; [
    rustc
    cargo
    rustfmt
    clippy
    pkg-config
    git
    just
    watchexec
    ripgrep
    coreutils
  ];
  libraryPath = pkgs.lib.makeLibraryPath libs;
  sha256sum = "${pkgs.coreutils}/bin/sha256sum";
in
pkgs.mkShell {
  packages = devTools ++ pythonTools ++ libs;

  shellHook = ''
    fail() {
      echo "[shell.nix] ERROR: $1" >&2
      exit 1
    }

    repo_root=$(git rev-parse --show-toplevel 2>/dev/null)
    if [ -z "$repo_root" ]; then
      repo_root=$(pwd)
    fi
    VENV_DIR="$repo_root/.venv"

    if [ -n "''${LD_LIBRARY_PATH:-}" ]; then
      export LD_LIBRARY_PATH=${libraryPath}:''${LD_LIBRARY_PATH}
    else
      export LD_LIBRARY_PATH=${libraryPath}
    fi

    if [ ! -d "$VENV_DIR" ] || [ ! -x "$VENV_DIR/bin/python" ]; then
      echo "[shell.nix] Creating virtualenv with ${python.name} at $VENV_DIR"
      ${python}/bin/python -m venv "$VENV_DIR" || fail "Failed to create virtualenv"
    fi

    export VIRTUAL_ENV="$VENV_DIR"
    export PATH="$VENV_DIR/bin:$PATH"

    REQ_FILE="$repo_root/dota_machine_gym/requirements.txt"
    REQ_STAMP="$VENV_DIR/.requirements-hash"
    if [ -f "$REQ_FILE" ]; then
      REQ_HASH=$(${sha256sum} "$REQ_FILE" | awk '{print $1}') || fail "Unable to compute hash for $REQ_FILE"
      if [ ! -f "$REQ_STAMP" ] || [ "$REQ_HASH" != "$(cat "$REQ_STAMP")" ]; then
        echo "[shell.nix] Installing Python requirements"
        "$VENV_DIR/bin/python" -m pip install --upgrade pip || fail "pip upgrade failed"
        "$VENV_DIR/bin/python" -m pip install -r "$REQ_FILE" || fail "pip install -r $REQ_FILE failed"
        echo "$REQ_HASH" > "$REQ_STAMP"
      fi
    fi

    export PYTHON_BIN="$VENV_DIR/bin/python"
    export RPC_SERVER_URL="http://127.0.0.1:5000"
    echo "Environment ready. PYTHON_BIN=$PYTHON_BIN"
  '';
}
