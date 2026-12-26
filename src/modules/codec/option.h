#pragma once

#include "common/option.h"

typedef enum FFCodecShowType: uint8_t {
    FF_CODEC_SHOW_TYPE_NONE = 0,
    FF_CODEC_SHOW_TYPE_ENCODER = 1 << 0,
    FF_CODEC_SHOW_TYPE_DECODER = 1 << 1,
    FF_CODEC_SHOW_TYPE_BOTH = FF_CODEC_SHOW_TYPE_ENCODER | FF_CODEC_SHOW_TYPE_DECODER,
} FFCodecShowType;

typedef enum FFCodecApi: uint8_t {
    FF_CODEC_API_AUTO = 0,
    FF_CODEC_API_VA_API,
    FF_CODEC_API_VDPAU,
    FF_CODEC_API_D3D12VA,
    FF_CODEC_API_D3D11VA,
    FF_CODEC_API_VIDEOTOOLBOX,
    FF_CODEC_API_MEDIACODEC,
    FF_CODEC_API_VULKAN,
} FFCodecApi;

typedef struct FFCodecOptions {
    FFModuleArgs moduleArgs;
    bool splitGPU;
    FFCodecApi api;
    FFCodecShowType showType;
} FFCodecOptions;

static_assert(sizeof(FFCodecOptions) <= FF_OPTION_MAX_SIZE, "FFCodecOptions size exceeds maximum allowed size");
