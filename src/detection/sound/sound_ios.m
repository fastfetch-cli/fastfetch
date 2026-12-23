#include "sound.h"

#import <AVFAudio/AVAudioSession.h>

const char* ffDetectSound(FFSoundOptions* options, FFlist* devices /* List of FFSoundDevice */) {
    AVAudioSession* session = AVAudioSession.sharedInstance;
    if (!session) {
        return "AVAudioSession.sharedInstance is nil";
    }

    NSArray<AVAudioSessionPortDescription*>* outputs = session.currentRoute.outputs;
    if (outputs.count == 0) {
        return "No audio output route found";
    }

    int volume = (int) (session.outputVolume * 100 + 0.5f);
    if (volume < 0) volume = 0;
    if (volume > 100) volume = 100;

    bool mainOnly = (options->soundType & FF_SOUND_TYPE_MAIN) != 0;
    uint32_t index = 0;
    for (AVAudioSessionPortDescription* port in outputs) {
        if (mainOnly && index > 0) {
            break;
        }

        FFSoundDevice* device = FF_LIST_ADD(FFSoundDevice, *devices);
        ffStrbufInitS(&device->identifier, port.UID.UTF8String);
        ffStrbufInitS(&device->name, port.portName.UTF8String);
        ffStrbufInitStatic(&device->platformApi, "AVAudioSession");
        device->volume = (uint8_t) volume;
        device->type = (index == 0 ? FF_SOUND_TYPE_MAIN : FF_SOUND_TYPE_NONE) | FF_SOUND_TYPE_ACTIVE;
        ++index;
    }

    return nullptr;
}
