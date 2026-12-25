#ifndef NEO_ULTRALIGHT_CAPI_GPUDRIVER_H
#define NEO_ULTRALIGHT_CAPI_GPUDRIVER_H

#include "CAPI_Types.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Unlike the packed C++ GPU types, the C API uses natural alignment. */
typedef struct {
  unsigned int texture_id;
  unsigned int width;
  unsigned int height;
  bool has_stencil_buffer;
  bool has_depth_buffer;
} ULRenderBuffer;

/* Vertex data remains byte-packed, exactly as in the C++ API. */
#pragma pack(push, 1)
typedef struct {
  float pos[2];
  unsigned char color[4];
  float obj[2];
} ULVertex_2f_4ub_2f;

typedef struct {
  float pos[2];
  unsigned char color[4];
  float tex[2];
  float obj[2];
  float data0[4];
  float data1[4];
  float data2[4];
  float data3[4];
  float data4[4];
  float data5[4];
  float data6[4];
} ULVertex_2f_4ub_2f_2f_28f;

typedef struct {
  float pos[2];
  unsigned int header_addr;
  unsigned int path_slot;
} ULVertex_2f_2ui;
#pragma pack(pop)

typedef enum {
  kVertexBufferFormat_2f_4ub_2f = 0,
  kVertexBufferFormat_2f_4ub_2f_2f_28f = 1,
  kVertexBufferFormat_2f_2ui = 2
} ULVertexBufferFormat;

typedef struct {
  ULVertexBufferFormat format;
  unsigned int size;
  unsigned char* data;
} ULVertexBuffer;

typedef unsigned int ULIndexType;
typedef struct {
  unsigned int size;
  unsigned char* data;
} ULIndexBuffer;

typedef enum {
  kShaderType_Fill = 0,
  kShaderType_FillPath = 1,
  kShaderType_FilterBasic = 2,
  kShaderType_FilterBlur = 3,
  kShaderType_FilterDropShadow = 4,
  kShaderType_FillPhoton = 5,
  kShaderType_FillPhotonGrid = 6
} ULShaderType;

typedef enum {
  kBlendFactor_Zero = 0,
  kBlendFactor_One = 1,
  kBlendFactor_SrcColor = 2,
  kBlendFactor_InvSrcColor = 3,
  kBlendFactor_SrcAlpha = 4,
  kBlendFactor_InvSrcAlpha = 5,
  kBlendFactor_DestColor = 6,
  kBlendFactor_InvDestColor = 7,
  kBlendFactor_DestAlpha = 8,
  kBlendFactor_InvDestAlpha = 9,
  kBlendFactor_SrcAlphaSaturate = 10
} ULBlendFactor;

typedef enum {
  kBlendEquation_Add = 0,
  kBlendEquation_Subtract = 1,
  kBlendEquation_RevSubtract = 2,
  kBlendEquation_Min = 3,
  kBlendEquation_Max = 4
} ULBlendEquation;

typedef struct {
  float data[16];
} ULMatrix4x4;
typedef struct {
  float value[4];
} ULvec4;

typedef struct {
  unsigned int viewport_width;
  unsigned int viewport_height;
  ULMatrix4x4 transform;
  bool enable_texturing;
  bool enable_blend;
  unsigned char blend_src_factor;
  unsigned char blend_dst_factor;
  unsigned char blend_equation;
  unsigned char shader_type;
  unsigned int render_buffer_id;
  unsigned int texture_1_id;
  unsigned int texture_2_id;
  unsigned int texture_3_id;
  unsigned int texture_4_id;
  int uniform_integer[8];
  float uniform_scalar[8];
  ULvec4 uniform_vector[8];
  unsigned char clip_size;
  ULMatrix4x4 clip[8];
  bool enable_scissor;
  ULIntRect scissor_rect;
} ULGPUState;

typedef enum {
  kCommandType_ClearRenderBuffer = 0,
  kCommandType_DrawGeometry = 1,
  kCommandType_Flush = 2
} ULCommandType;

typedef struct {
  unsigned char command_type;
  ULGPUState gpu_state;
  unsigned int geometry_id;
  unsigned int indices_count;
  unsigned int indices_offset;
} ULCommand;

typedef struct {
  unsigned int size;
  ULCommand* commands;
} ULCommandList;

typedef enum {
  kULGPUTextureFlag_RenderTarget = 1 << 0,
  kULGPUTextureFlag_Antialiased = 1 << 1,
  kULGPUTextureFlag_Immutable = 1 << 2
} ULGPUTextureFlags;

typedef enum {
  kULGPUCompressedFormat_BC1_BC3 = 1 << 0,
  kULGPUCompressedFormat_BC7 = 1 << 1
} ULGPUCompressedFormat;

typedef struct {
  unsigned int compressed_formats;
  unsigned int supports_msaa;
  unsigned int max_texture_dimension;
  unsigned int max_msaa_samples;
  unsigned int max_geometry_size;
  unsigned int supports_partial_redraw;
} ULGPUDeviceCaps;

typedef void (*ULGPUDriverBeginSynchronizeCallback)(void);
typedef void (*ULGPUDriverEndSynchronizeCallback)(void);
typedef unsigned int (*ULGPUDriverNextTextureIdCallback)(void);
typedef void (*ULGPUDriverCreateTextureCallback)(unsigned int texture_id, ULBitmap bitmap,
                                                 unsigned int flags);
typedef void (*ULGPUDriverUpdateTextureCallback)(unsigned int texture_id, ULBitmap bitmap,
                                                 ULIntRect dirty_rect);
typedef void (*ULGPUDriverDestroyTextureCallback)(unsigned int texture_id);
typedef unsigned int (*ULGPUDriverNextRenderBufferIdCallback)(void);
typedef void (*ULGPUDriverCreateRenderBufferCallback)(unsigned int render_buffer_id,
                                                       ULRenderBuffer buffer);
typedef void (*ULGPUDriverDestroyRenderBufferCallback)(unsigned int render_buffer_id);
typedef unsigned int (*ULGPUDriverNextGeometryIdCallback)(void);
typedef void (*ULGPUDriverCreateGeometryCallback)(unsigned int geometry_id,
                                                   ULVertexBuffer vertices,
                                                   ULIndexBuffer indices);
typedef void (*ULGPUDriverUpdateGeometryCallback)(unsigned int geometry_id,
                                                   ULVertexBuffer vertices,
                                                   ULIndexBuffer indices);
typedef void (*ULGPUDriverDestroyGeometryCallback)(unsigned int geometry_id);
typedef void (*ULGPUDriverUpdateCommandListCallback)(ULCommandList list);
typedef void (*ULGPUDriverGetDeviceCapsCallback)(ULGPUDeviceCaps* caps);

typedef struct {
  ULGPUDriverBeginSynchronizeCallback begin_synchronize;
  ULGPUDriverEndSynchronizeCallback end_synchronize;
  ULGPUDriverNextTextureIdCallback next_texture_id;
  ULGPUDriverCreateTextureCallback create_texture;
  ULGPUDriverUpdateTextureCallback update_texture;
  ULGPUDriverDestroyTextureCallback destroy_texture;
  ULGPUDriverNextRenderBufferIdCallback next_render_buffer_id;
  ULGPUDriverCreateRenderBufferCallback create_render_buffer;
  ULGPUDriverDestroyRenderBufferCallback destroy_render_buffer;
  ULGPUDriverNextGeometryIdCallback next_geometry_id;
  ULGPUDriverCreateGeometryCallback create_geometry;
  ULGPUDriverUpdateGeometryCallback update_geometry;
  ULGPUDriverDestroyGeometryCallback destroy_geometry;
  ULGPUDriverUpdateCommandListCallback update_command_list;
  ULGPUDriverGetDeviceCapsCallback get_device_caps; /* May be NULL. */
} ULGPUDriver;

ULExport ULMatrix4x4 ulApplyProjection(ULMatrix4x4 transform, float viewport_width,
                                       float viewport_height, bool flip_y);
ULExport void ulPlatformSetGPUDriver(ULGPUDriver gpu_driver);

/* Optional built-in DX12/wgpu implementation (the Rust `dx12` feature).
 * `view_key` is any stable non-zero value unique to a live View (its handle is suitable).
 * Returned targets are empty when initialization, validation, or rendering fails.
 * Error strings follow neoGpuFreeError's ownership contract.
 */
ULExport bool neoGpuDriverUseWgpu(char** error);
ULExport void neoGpuDriverDisableWgpu(void);
ULExport ULRenderTarget neoGpuDriverRenderView(uintptr_t view_key, uint32_t width,
                                                uint32_t height, const void* bgra_pixels,
                                                size_t size, size_t row_bytes, char** error);
ULExport void neoGpuDriverDestroyView(uintptr_t view_key);

#ifdef __cplusplus
}
#endif
#endif
