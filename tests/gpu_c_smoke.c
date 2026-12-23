#include <neo_ultralight/gpu.h>
#include <assert.h>
#include <stdio.h>
#include <string.h>

int main(void) {
  char* error = NULL;
  NeoGpuTexture* invalid = neoGpuCreateTexture(NULL, 1, 1, &error);
  assert(invalid == NULL && error != NULL);
  assert(strstr(error, "context") != NULL);
  neoGpuFreeError(error);

  error = NULL;
  NeoGpuContext* context = neoGpuCreateContext(&error);
  if (context == NULL) {
    /* A machine without a Dx12 adapter must fail cleanly, not crash. */
    assert(error != NULL);
    printf("No Dx12 adapter: %s\n", error);
    neoGpuFreeError(error);
    return 0;
  }
  assert(error == NULL);

  NeoGpuTexture* texture = neoGpuCreateTexture(context, 3, 2, &error);
  assert(texture != NULL && error == NULL);
  assert(neoGpuTextureGetWidth(texture) == 3);
  assert(neoGpuTextureGetHeight(texture) == 2);
  assert(neoGpuTextureGetRowBytes(texture) == 12);
  assert(neoGpuTextureGetSize(texture) == 24);

  const unsigned char source[] = {
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 90, 91, 92, 93,
    21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32
  };
  assert(neoGpuTextureUpload(texture, source, sizeof(source), 16, &error));
  assert(error == NULL);

  unsigned char actual[40];
  memset(actual, 0xa5, sizeof(actual));
  assert(neoGpuTextureReadback(texture, actual, sizeof(actual), 20, &error));
  assert(error == NULL);
  assert(memcmp(actual, source, 12) == 0);
  assert(memcmp(actual + 20, source + 16, 12) == 0);
  assert(actual[12] == 0xa5 && actual[39] == 0xa5);

  assert(!neoGpuTextureUpload(texture, source, sizeof(source) - 1, 16, &error));
  assert(error != NULL);
  neoGpuFreeError(error);

  neoGpuDestroyTexture(texture);
  neoGpuDestroyContext(context);
  return 0;
}
