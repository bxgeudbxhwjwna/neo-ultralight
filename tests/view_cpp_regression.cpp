#include <Ultralight/Renderer.h>

#include <cassert>
#include <cstdint>
#include <stdexcept>

using namespace ultralight;

struct ThrowingListener : LoadListener {
  void OnWindowObjectReady(View*, uint64_t, bool, const String&) override {
    throw std::runtime_error("listener failure");
  }
};

static uint8_t* Pixel(RefPtr<Bitmap> bitmap) {
  return static_cast<uint8_t*>(bitmap->LockPixels());
}

int main() {
  ViewConfig view_config;
  view_config.enable_javascript = true;
  auto renderer = Renderer::Create();
  auto view = renderer->CreateView(2, 2, view_config, nullptr);

  // The C callback registrations own the bridge. Replacing, clearing and
  // destroying listeners must not delete the same allocation twice.
  ThrowingListener listener;
  view->set_load_listener(&listener);
  view->set_load_listener(&listener);
  bool caught = false;
  try {
    view->LoadHTML("<html><body>first</body></html>");
  } catch (const std::runtime_error&) {
    caught = true;
  }
  assert(caught && "C++ listener exception must return to its C++ caller");
  view->set_load_listener(nullptr);

  view->LoadHTML("<html><body style='background:#ff0000'>first</body></html>");
  renderer->Render();
  auto first = static_cast<BitmapSurface*>(view->surface())->bitmap();
  assert(first);
  auto first_red = Pixel(first)[2];
  first->UnlockPixels();

  view->LoadHTML("<html><body style='background:#00ff00'>second</body></html>");
  renderer->Render();
  auto second = static_cast<BitmapSurface*>(view->surface())->bitmap();
  assert(second);
  auto second_red = Pixel(second)[2];
  second->UnlockPixels();
  assert(first_red != second_red && "View bitmap must not be a stale first-frame copy");
  return 0;
}
