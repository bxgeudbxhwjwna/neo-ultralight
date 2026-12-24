#include <Ultralight/CAPI/CAPI_JSObject.h>
#include <JavaScriptCore/JavaScript.h>
#include <Ultralight/platform/Platform.h>

#include <cassert>
#include <cstddef>
#include <type_traits>

using namespace ultralight;
static_assert(sizeof(GPUState) == 820, "C++ GPUState is packed");
static_assert(sizeof(Command) == 833, "C++ Command is packed");
static_assert(offsetof(Command, gpu_state) == 1, "C++ command state offset");
static_assert(offsetof(Command, geometry_id) == 821, "C++ command geometry offset");
static_assert(sizeof(ULCommand) == 844, "C command remains naturally aligned");
static_assert(std::is_same_v<decltype(detail::ToC(GPUState{})), ULGPUState>);

int main() {
  GPUState source{};
  source.viewport_width = 640;
  source.viewport_height = 480;
  source.render_buffer_id = 0x12345678;
  source.texture_4_id = 99;
  source.uniform_integer[7] = -7;
  source.uniform_scalar[6] = 1.25f;
  source.uniform_vector[5] = {1.0f, 2.0f, 3.0f, 4.0f};
  source.clip_size = 1;
  source.clip[0].data[15] = 3.5f;
  source.enable_scissor = true;
  source.scissor_rect = {1, 2, 3, 4};
  const auto converted = detail::ToC(source);
  assert(converted.viewport_width == 640 && converted.viewport_height == 480);
  assert(converted.render_buffer_id == 0x12345678 && converted.texture_4_id == 99);
  assert(converted.uniform_integer[7] == -7 && converted.uniform_scalar[6] == 1.25f);
  assert(converted.uniform_vector[5].value[3] == 4.0f);
  assert(converted.clip[0].data[15] == 3.5f);
  assert(converted.enable_scissor && converted.scissor_rect.bottom == 4);

  Command command{};
  command.command_type = CommandType::DrawGeometry;
  command.gpu_state = source;
  command.geometry_id = 11;
  command.indices_count = 6;
  CommandList list{1, &command};
  std::vector<ULCommand> storage;
  const auto c_list = detail::ToC(list, storage);
  assert(c_list.size == 1 && storage.size() == 1);
  assert(storage[0].geometry_id == 11 && storage[0].indices_count == 6);
  assert(storage[0].gpu_state.render_buffer_id == 0x12345678);
  return 0;
}
