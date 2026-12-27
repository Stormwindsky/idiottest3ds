/* SPDX-License-Identifier: MIT-0 OR 0BSD
 * Nintendo 3DS layer: white top screen, game and stylus on the bottom screen. */
#include <3ds.h>
#include <citro2d.h>
#include <stdio.h>
#include <stdlib.h>
#include "core.h"

static C3D_Tex tex;
static bool dirty = true;
static uint16_t pixels[320 * PIC_H];
static int pic_w;

void gfx_changed(void) { dirty = true; }

/* Copies the current picture into a 512x256 RGB565 texture (tiled layout). */
static void upload(bool zoom) {
    core_picture(zoom, pixels, &pic_w);
    u16 *dst = tex.data;
    for (int y = 0; y < PIC_H; y++)
        for (int x = 0; x < pic_w; x++) {
            u32 m = (x & 1) | ((y & 1) << 1) | ((x & 2) << 1) | ((y & 2) << 2) | ((x & 4) << 2) | ((y & 4) << 3);
            dst[(((y >> 3) * (512 >> 3) + (x >> 3)) << 6) + m] = pixels[y * pic_w + x];
        }
    C3D_TexFlush(&tex);
    dirty = false;
}

static C2D_TextBuf textbuf;
static void text(float x, float y, float scale, u32 color, const char *s) {
    C2D_Text t;
    C2D_TextParse(&t, textbuf, s);
    C2D_TextOptimize(&t);
    C2D_DrawText(&t, C2D_WithColor | C2D_WordWrap, x, y, 0.5f, scale, scale, color, 304.0f);
}

/* Shown at every start, two pages. */
static void notice(int page) {
    u32 black = C2D_Color32(0, 0, 0, 255), red = C2D_Color32(190, 0, 0, 255), grey = C2D_Color32(90, 90, 90, 255);
    if (page == 0) {
        text(8, 8, 0.7f, red, "PLEASE READ (1/2)");
        text(8, 40, 0.5f, black, "The Idiot Test was created by Ryan Curtis. All rights reserved.");
        text(8, 80, 0.5f, black, "This is an UNOFFICIAL 3DS port.");
        text(8, 104, 0.5f, black,
             "This is not a horror game and it can be played by younger players, but it contains some "
             "mildly rude words, such as \"idiot\".");
        text(8, 180, 0.45f, grey, "Play on this screen with the stylus. Hold L or R to magnify small text.");
    } else {
        text(8, 8, 0.7f, red, "RIGHTS AND LICENSES (2/2)");
        text(8, 38, 0.45f, black, "Game: (c) Ryan Curtis, all rights reserved. The game is NOT free or open source.");
        text(8, 74, 0.45f, black, "3DS porting software and engine: created by Stormwindsky, MIT-0 and 0BSD.");
        text(8, 110, 0.45f, black, "banner.png: by Stormwindsky, CC0 1.0.");
        text(8, 132, 0.45f, black, "banner.wav: by pyro13djt (freesound.org), CC0 1.0.");
    }
    text(8, 216, 0.5f, red, "Tap the screen to continue.   START: quit");
}

static uint8_t *read_all(const char *path, size_t *size) {
    FILE *f = fopen(path, "rb");
    if (!f) return NULL;
    fseek(f, 0, SEEK_END);
    long n = ftell(f);
    rewind(f);
    uint8_t *d = malloc(n);
    if (d && fread(d, 1, n, f) != (size_t)n) { free(d); d = NULL; }
    fclose(f);
    *size = n;
    return d;
}

int main(void) {
    gfxInitDefault();
    romfsInit();
    C3D_Init(C3D_DEFAULT_CMDBUF_SIZE);
    C2D_Init(C2D_DEFAULT_MAX_OBJECTS);
    C2D_Prepare();
    C3D_RenderTarget *top = C2D_CreateScreenTarget(GFX_TOP, GFX_LEFT);
    C3D_RenderTarget *bot = C2D_CreateScreenTarget(GFX_BOTTOM, GFX_LEFT);
    textbuf = C2D_TextBufNew(4096);
    C3D_TexInit(&tex, 512, 256, GPU_RGB565);
    C3D_TexSetFilter(&tex, GPU_LINEAR, GPU_LINEAR);

    size_t size = 0;
    uint8_t *data = read_all("romfs:/game.bin", &size);
    bool ok = data && core_load(data, size);

    int page = 0, frames = 0;
    bool zoom = false, wait_lift = false;
    u64 next = 0;
    while (ok && aptMainLoop()) {
        hidScanInput();
        u32 down = hidKeysDown(), held = hidKeysHeld(), up = hidKeysUp();
        if (down & KEY_START) break;
        touchPosition t;
        hidTouchRead(&t);
        if (page < 2) {
            if ((down & (KEY_TOUCH | KEY_A)) && frames > 30) {
                page++;
                frames = 0;
                if (page == 2) { core_start(); next = osGetTime() + 200; wait_lift = true; }
            }
        } else {
            bool z = (held & (KEY_L | KEY_R)) != 0;
            if (z != zoom) { zoom = z; core_release(); dirty = true; }
            if (wait_lift) {
                if (!(held & KEY_TOUCH)) wait_lift = false;
            } else if (!zoom) {
                /* The picture is 300 wide, centred: 10 pixels on each side. */
                if (down & KEY_TOUCH) core_touch(t.px - 10, t.py);
                else if (held & KEY_TOUCH) core_drag(t.px - 10, t.py);
                if (up & KEY_TOUCH) core_release();
            }
            u64 now = osGetTime();
            if (now >= next) {
                core_tick();
                next += 200;
                if (now >= next) next = now + 200; /* after sleep or HOME menu */
            }
        }

        C3D_FrameBegin(C3D_FRAME_SYNCDRAW);
        if (page == 2 && dirty) upload(zoom);
        C2D_TextBufClear(textbuf);
        C2D_TargetClear(top, C2D_Color32(255, 255, 255, 255)); /* white top screen */
        C2D_SceneBegin(top);
        C2D_TargetClear(bot, C2D_Color32(255, 255, 255, 255));
        C2D_SceneBegin(bot);
        if (page < 2) {
            notice(page);
        } else {
            Tex3DS_SubTexture sub = {pic_w, PIC_H, 0.0f, 1.0f, pic_w / 512.0f, 1.0f - PIC_H / 256.0f};
            C2D_Image img = {&tex, &sub};
            C2D_DrawImageAt(img, (320 - pic_w) / 2, 0, 0.5f, NULL, 1.0f, 1.0f);
        }
        C3D_FrameEnd(0);
        frames++;
    }

    C3D_TexDelete(&tex);
    C2D_TextBufDelete(textbuf);
    C2D_Fini();
    C3D_Fini();
    romfsExit();
    gfxExit();
    return 0;
}
