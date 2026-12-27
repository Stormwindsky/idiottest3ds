/* SPDX-License-Identifier: MIT-0 OR 0BSD */
#ifndef CORE_H
#define CORE_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define PIC_H 240

bool core_load(const uint8_t *data, size_t size);
void core_start(void);
void core_tick(void);                  /* 5 times per second, like the original */
void core_touch(int x, int y);         /* stylus down, picture coordinates */
void core_drag(int x, int y);
void core_release(void);
int core_frame(void);                  /* 0..200 */

/* Current picture, and the zoomed one. Writes width*240 RGB565 pixels. */
void core_picture(bool zoom, uint16_t *out, int *width);

/* provided by the platform: the picture changed */
void gfx_changed(void);
#endif
