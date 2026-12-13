# Sourced by the build scripts. CI runners sometimes get a one-off error from a host, so retry on any error.
download() {
  curl -fsSL --retry "${DOWNLOAD_RETRIES:-5}" --retry-all-errors \
    --retry-delay "${DOWNLOAD_RETRY_DELAY:-5}" -o "$2" "$1"
}
