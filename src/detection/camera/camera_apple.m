#include "camera.h"
#include "common/io.h"

#import <AVFoundation/AVCaptureDevice.h>
#include <TargetConditionals.h>

// warning: 'AVCaptureDeviceTypeExternalUnknown' is deprecated
#pragma GCC diagnostic ignored "-Wdeprecated-declarations"

#if TARGET_OS_OSX
#ifdef MAC_OS_VERSION_14_0
// To make fastfetch compiled on newer macOS versions runs on older ones
[[clang::weak_import]] AVF_EXPORT AVCaptureDeviceType const AVCaptureDeviceTypeExternal;
#endif
#endif

const char* ffDetectCamera(FFlist* result)
{
    #if defined(MAC_OS_X_VERSION_10_15) || TARGET_OS_IPHONE
    FF_SUPPRESS_IO(); // #822

    #if TARGET_OS_OSX
    AVCaptureDeviceType deviceType = nullptr;

    #ifdef MAC_OS_VERSION_14_0
    if (&AVCaptureDeviceTypeExternal)
        deviceType = AVCaptureDeviceTypeExternal;
    #endif
    if (deviceType == nullptr)
        deviceType = AVCaptureDeviceTypeExternalUnknown;

    NSArray<AVCaptureDeviceType>* deviceTypes = @[AVCaptureDeviceTypeBuiltInWideAngleCamera, deviceType];
    #else
    // `AVCaptureDeviceTypeExternalUnknown` is not available on iOS
    NSArray<AVCaptureDeviceType>* deviceTypes = @[AVCaptureDeviceTypeBuiltInWideAngleCamera];
    #endif

    AVCaptureDeviceDiscoverySession* session = [AVCaptureDeviceDiscoverySession discoverySessionWithDeviceTypes:deviceTypes
                                                                                mediaType:AVMediaTypeVideo
                                                                                position:AVCaptureDevicePositionUnspecified];
    if (!session)
        return "Failed to create AVCaptureDeviceDiscoverySession";

    for (AVCaptureDevice* device in session.devices)
    {
        FFCameraResult* camera = FF_LIST_ADD(FFCameraResult, *result);
        ffStrbufInitS(&camera->name, device.localizedName.UTF8String);
#if TARGET_OS_IPHONE
        ffStrbufInit(&camera->vendor);
        if (@available(iOS 14.0, *))
            ffStrbufInitS(&camera->vendor, device.manufacturer.UTF8String);
#else
        ffStrbufInitS(&camera->vendor, device.manufacturer.UTF8String);
#endif
        ffStrbufInitS(&camera->id, device.uniqueID.UTF8String);
        ffStrbufInit(&camera->colorspace);
        switch (device.activeColorSpace)
        {
            case AVCaptureColorSpace_sRGB: ffStrbufInitStatic(&camera->colorspace, "sRGB"); break;
            case AVCaptureColorSpace_P3_D65: ffStrbufInitStatic(&camera->colorspace, "P3-D65"); break;
            case 2 /*AVCaptureColorSpace_HLG_BT2020*/: ffStrbufInitStatic(&camera->colorspace, "BT2020-HLG"); break;
            case 3 /*AVCaptureColorSpace_AppleLog*/: ffStrbufInitStatic(&camera->colorspace, "AppleLog"); break;
            case 4 /*AVCaptureColorSpace_AppleLog2*/: ffStrbufInitStatic(&camera->colorspace, "AppleLog2"); break;
        }

        CMVideoDimensions size = CMVideoFormatDescriptionGetDimensions(device.activeFormat.formatDescription);
        camera->width = size.width < 0 ? 0 : (uint32_t) size.width;
        camera->height = size.height < 0 ? 0 : (uint32_t) size.height;
    }
    return nullptr;
    #else
    return "No support for old MacOS version";
    #endif
}
