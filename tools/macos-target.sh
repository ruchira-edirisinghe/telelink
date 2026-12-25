# The oldest macOS each processor's part has to run on. Read by the other macOS scripts.
processor="$(uname -m)"
case "$processor" in
    arm64) export MACOSX_DEPLOYMENT_TARGET=14.0 ;;
    x86_64) export MACOSX_DEPLOYMENT_TARGET=12.0 ;;
esac
