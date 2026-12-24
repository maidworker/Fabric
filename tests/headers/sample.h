#ifndef SAMPLE_H
#define SAMPLE_H
#include <stdint.h>
#include <stdbool.h>
#ifdef __cplusplus
extern "C" {
#endif
#define SAMPLE_API
#define SAMPLE_CALL
#define SAMPLE_VERSION_MAJOR 3
#define SAMPLE_VERSION ((SAMPLE_VERSION_MAJOR << 16) | 2)
#define SAMPLE_NAME "sample lib"
#define SAMPLE_PI 3.14159f
#define BIT(n) (1u << (n))
#define FLAG_A 0x01
#define FLAG_B (FLAG_A << 1)
typedef enum SampleMode { MODE_OFF = 0, MODE_ON, MODE_AUTO = 10, MODE_LAST = MODE_AUTO + 1 } SampleMode;
typedef struct Vec2 { float x; float y; } Vec2;
typedef struct Color { uint8_t r, g, b, a; } Color;
typedef struct Rect { Vec2 pos; Vec2 size; int32_t tags[4]; } Rect;
typedef struct Big { double a, b, c; } Big;
typedef struct Flags { unsigned lo : 3; unsigned hi : 5; int32_t rest; } Flags;
typedef struct Handle Handle;
typedef void (*SampleCallback)(int code, void *user);
typedef union Number { int32_t i; float f; } Number;
SAMPLE_API int SAMPLE_CALL sample_add(int a, int b);
SAMPLE_API const char *sample_name(void);
SAMPLE_API Vec2 sample_scale(Vec2 v, float k);
SAMPLE_API float sample_dot(Vec2 a, Vec2 b);
SAMPLE_API Color sample_tint(Color c, uint8_t delta);
SAMPLE_API Big sample_big(double x);
SAMPLE_API double sample_big_sum(Big b);
SAMPLE_API Handle *sample_open(const char *path, SampleMode mode);
SAMPLE_API void sample_close(Handle *h);
SAMPLE_API int sample_fill(uint8_t *buffer, size_t length, uint8_t value);
SAMPLE_API void sample_set_callback(Handle *h, SampleCallback cb, void *user);
SAMPLE_API int sample_printf(const char *fmt, ...);
SAMPLE_API Number sample_number(int i);
SAMPLE_API bool sample_is_ok(bool flag);
SAMPLE_API void sample_rect_area(const Rect *r, float *out);
SAMPLE_API int64_t sample_big_int(void);
static inline int helper(int x) { return x + 1; }
extern int sample_global;
#ifdef __cplusplus
}
#endif
#endif
