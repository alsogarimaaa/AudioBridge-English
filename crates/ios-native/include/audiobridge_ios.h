#ifndef AUDIOBRIDGE_IOS_H
#define AUDIOBRIDGE_IOS_H
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
int audiobridge_ios_start(const char *data_dir, const char *device_name, const char *app_version);
int audiobridge_ios_add_peer(const char *pairing_uri);
int audiobridge_ios_disconnect(void);
size_t audiobridge_ios_render(float *interleaved_stereo, size_t frames);
size_t audiobridge_ios_status(char *destination, size_t capacity);
#ifdef __cplusplus
}
#endif
#endif
