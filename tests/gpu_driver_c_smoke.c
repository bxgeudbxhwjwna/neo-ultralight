#include <Ultralight/CAPI/CAPI_GPUDriver.h>

#include <stddef.h>
#include <stdio.h>

/* Keep this in lockstep with the natural-alignment contract in CAPI_GPUDriver.h. */
#define CHECK_LAYOUT(type, size, alignment)                                                        \
  _Static_assert(sizeof(type) == (size), #type " size");                                           \
  _Static_assert(_Alignof(type) == (alignment), #type " alignment")
#define CHECK_OFFSET(type, field, offset)                                                          \
  _Static_assert(offsetof(type, field) == (offset), #type "." #field " offset")

CHECK_LAYOUT(ULRenderBuffer, 16, 4);
CHECK_LAYOUT(ULVertex_2f_4ub_2f, 20, 1);
CHECK_LAYOUT(ULVertex_2f_4ub_2f_2f_28f, 140, 1);
CHECK_LAYOUT(ULVertex_2f_2ui, 16, 1);
CHECK_LAYOUT(ULMatrix4x4, 64, 4);
CHECK_LAYOUT(ULvec4, 16, 4);
CHECK_LAYOUT(ULGPUDeviceCaps, 24, 4);
CHECK_LAYOUT(ULGPUState, 828, 4);
CHECK_LAYOUT(ULCommand, 844, 4);

CHECK_OFFSET(ULVertex_2f_4ub_2f, color, 8);
CHECK_OFFSET(ULVertex_2f_4ub_2f, obj, 12);
CHECK_OFFSET(ULVertex_2f_4ub_2f_2f_28f, tex, 12);
CHECK_OFFSET(ULVertex_2f_4ub_2f_2f_28f, obj, 20);
CHECK_OFFSET(ULVertex_2f_4ub_2f_2f_28f, data0, 28);
CHECK_OFFSET(ULVertex_2f_4ub_2f_2f_28f, data6, 124);
CHECK_OFFSET(ULVertex_2f_2ui, header_addr, 8);
CHECK_OFFSET(ULVertex_2f_2ui, path_slot, 12);

CHECK_OFFSET(ULGPUState, transform, 8);
CHECK_OFFSET(ULGPUState, enable_texturing, 72);
CHECK_OFFSET(ULGPUState, blend_src_factor, 74);
CHECK_OFFSET(ULGPUState, blend_dst_factor, 75);
CHECK_OFFSET(ULGPUState, blend_equation, 76);
CHECK_OFFSET(ULGPUState, shader_type, 77);
CHECK_OFFSET(ULGPUState, render_buffer_id, 80);
CHECK_OFFSET(ULGPUState, texture_1_id, 84);
CHECK_OFFSET(ULGPUState, texture_4_id, 96);
CHECK_OFFSET(ULGPUState, uniform_integer, 100);
CHECK_OFFSET(ULGPUState, uniform_scalar, 132);
CHECK_OFFSET(ULGPUState, uniform_vector, 164);
CHECK_OFFSET(ULGPUState, clip_size, 292);
CHECK_OFFSET(ULGPUState, clip, 296);
CHECK_OFFSET(ULGPUState, enable_scissor, 808);
CHECK_OFFSET(ULGPUState, scissor_rect, 812);
CHECK_OFFSET(ULCommand, command_type, 0);
CHECK_OFFSET(ULCommand, gpu_state, 4);
CHECK_OFFSET(ULCommand, geometry_id, 832);
CHECK_OFFSET(ULCommand, indices_count, 836);
CHECK_OFFSET(ULCommand, indices_offset, 840);

_Static_assert(kVertexBufferFormat_2f_2ui == 2, "instance vertex format value");
_Static_assert(kShaderType_FilterBasic == 2 && kShaderType_FillPhotonGrid == 6,
               "shader enum values");
_Static_assert(kBlendFactor_InvSrcAlpha == 5 && kBlendFactor_SrcAlphaSaturate == 10,
               "blend factor values");
_Static_assert(kBlendEquation_Add == 0 && kBlendEquation_Max == 4, "blend equation values");
_Static_assert(kCommandType_Flush == 2, "flush command value");
_Static_assert(kULGPUTextureFlag_RenderTarget == 1 && kULGPUTextureFlag_Antialiased == 2 &&
                   kULGPUTextureFlag_Immutable == 4,
               "texture flag values");
_Static_assert(kULGPUCompressedFormat_BC1_BC3 == 1 && kULGPUCompressedFormat_BC7 == 2,
               "compressed format values");

int main(void) {
  ULGPUDriver driver = {0};
  ULGPUDeviceCaps caps = {0};
  /* Device caps are optional and must not make an otherwise complete driver invalid. */
  driver.get_device_caps = NULL;
  (void)driver;
  (void)caps;
  puts("UL GPUDriver C layout checks passed; no GPU is required.");
  return 0;
}
