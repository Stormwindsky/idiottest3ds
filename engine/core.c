/* SPDX-License-Identifier: MIT-0 OR 0BSD
 * Screens + touch buttons. No Flash player, no ActionScript. */
#include <stdlib.h>
#include <string.h>
#include "core.h"

#define NONE 0xFFFF

typedef struct { uint32_t uid; int press, release, x, y, w, h; const uint8_t *mask, *down; } Button;
typedef struct { int pic, zoom, jump, play, n; Button *b; } Frame;
typedef struct { int w; const uint8_t *data; size_t len; } Pic;

static Frame *frames;
static Pic *pics;
static int n_frames, n_pics, current;
static bool playing, down, inside;
static uint32_t held; /* uid of the button under the stylus */

static const uint8_t *p, *end;
static const uint8_t *take(size_t n) {
    if ((size_t)(end - p) < n) { p = end; return NULL; }
    const uint8_t *r = p; p += n; return r;
}
static unsigned u16(void) { const uint8_t *b = take(2); return b ? b[0] | b[1] << 8 : 0; }
static uint32_t u32(void) { uint32_t lo = u16(); return lo | (uint32_t)u16() << 16; }

bool core_load(const uint8_t *data, size_t size) {
    p = data; end = data + size;
    if (size < 12 || memcmp(take(4), "IDT1", 4)) return false;
    n_frames = u32(); n_pics = u32();
    frames = calloc(n_frames, sizeof *frames);
    pics = calloc(n_pics, sizeof *pics);
    if (!frames || !pics) return false;
    for (int i = 0; i < n_pics; i++) {
        pics[i].w = u32(); pics[i].len = u32();
        if (!(pics[i].data = take(pics[i].len))) return false;
    }
    for (int i = 0; i < n_frames; i++) {
        Frame *f = &frames[i];
        u32();
        f->pic = u16(); f->zoom = u16(); f->jump = u16(); f->play = u16(); f->n = u16();
        f->b = calloc(f->n + 1, sizeof(Button));
        if (!f->b) return false;
        for (int k = 0; k < f->n; k++) {
            Button *b = &f->b[k];
            b->uid = u32(); b->press = u16(); b->release = u16();
            b->x = u16(); b->y = u16(); b->w = u16(); b->h = u16();
            b->mask = take((size_t)b->w * b->h);
            b->down = take((size_t)b->w * b->h * 2);
            if (!b->mask || !b->down) return false;
        }
    }
    return true;
}

/* Goes to a frame and runs its script (stop or jump). */
static void go(int frame, bool play) {
    for (int guard = 0; guard < 8; guard++) {
        current = frame >= 0 && frame < n_frames ? frame : 0;
        const Frame *f = &frames[current];
        if (f->play == 0) play = false;
        if (f->play == 1) play = true;
        if (f->jump == NONE) break;
        frame = f->jump; /* gotoAndPlay in a frame script */
        play = f->play == 1;
    }
    playing = play;
    gfx_changed();
}

void core_start(void) { down = false; held = 0; go(0, true); }
int core_frame(void) { return current; }

void core_tick(void) {
    if (playing) go((current + 1) % n_frames, true);
}

static const Button *find(uint32_t uid) {
    const Frame *f = &frames[current];
    for (int i = 0; i < f->n; i++) if (f->b[i].uid == uid) return &f->b[i];
    return NULL;
}

static bool hits(const Button *b, int x, int y) {
    x -= b->x; y -= b->y;
    return x >= 0 && y >= 0 && x < b->w && y < b->h && b->mask[y * b->w + x];
}

void core_touch(int x, int y) {
    const Frame *f = &frames[current];
    down = true;
    for (int i = f->n - 1; i >= 0; i--) { /* topmost first */
        const Button *b = &f->b[i];
        if (!hits(b, x, y)) continue;
        if (b->press != NONE) { held = 0; go(b->press, true); return; } /* trap buttons */
        held = b->uid; inside = true;
        gfx_changed();
        return;
    }
}

void core_drag(int x, int y) {
    const Button *b = held ? find(held) : NULL;
    if (b && inside != hits(b, x, y)) { inside = !inside; gfx_changed(); }
}

void core_release(void) {
    if (!down) return;
    down = false;
    const Button *b = held ? find(held) : NULL;
    held = 0;
    if (b && inside && b->release != NONE) go(b->release, true);
    else gfx_changed();
}

void core_picture(bool zoom, uint16_t *out, int *width) {
    const Frame *f = &frames[current];
    const Pic *pic = &pics[zoom ? f->zoom : f->pic];
    int total = pic->w * PIC_H, n = 0;
    for (size_t i = 0; i + 4 <= pic->len; i += 4) {
        int count = pic->data[i] | pic->data[i + 1] << 8;
        uint16_t c = pic->data[i + 2] | pic->data[i + 3] << 8;
        while (count-- && n < total) out[n++] = c;
    }
    *width = pic->w;
    const Button *b = !zoom && held && inside ? find(held) : NULL;
    if (b)
        for (int y = 0; y < b->h; y++)
            for (int x = 0; x < b->w; x++) {
                const uint8_t *s = b->down + (y * b->w + x) * 2;
                out[(b->y + y) * pic->w + b->x + x] = s[0] | s[1] << 8;
            }
}
