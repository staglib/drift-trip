// Runs one AsciiWm scene and writes its grid of characters to stdout.
// SPDX-License-Identifier: GPL-3.0-or-later
//
//   asciiwm-renderer SCENE
//
// Commands on stdin, one per line:
//   S w h    the size of the picture, in units of 7x12 per character
//   P x y    the pointer, 0 to 1 on both axes; advances the scene by one step
// Every command is answered by one struct frame, followed by the rows that changed.
// The scenes keep their state in globals, so there is one process per picture.
#define _GNU_SOURCE
#include <errno.h>
#include <math.h>
#include <signal.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <time.h>
#include <unistd.h>
static int64_t now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000000LL + t.tv_nsec / 1000;
}
static float day_seconds(void) {
    struct timespec t;
    struct tm tm;
    clock_gettime(CLOCK_REALTIME, &t);
    localtime_r(&t.tv_sec, &tm);
    return tm.tm_hour * 3600 + tm.tm_min * 60 + tm.tm_sec + t.tv_nsec * 1e-9f;
}
#define CELLS_ONLY
#include "scenes/paint.h"

struct frame {
    int32_t columns, rows; // the whole grid
    int32_t first, count;  // the rows that follow
    int32_t alive;         // the scene still moves: ask again even if the pointer rests
    int32_t pace;          // microseconds between steps the scene was made for
};
static struct slot sheet;

static bool send_all(const void *data, size_t n) {
    for (const char *p = data; n;) {
        ssize_t done = write(STDOUT_FILENO, p, n);
        if (done < 0 && errno == EINTR)
            continue;
        if (done <= 0)
            return false;
        p += done, n -= done;
    }
    return true;
}
static bool answer(bool draw, bool moving) {
    int columns = (sheet.w + CW - 1) / CW, rows = (sheet.h + CH - 1) / CH;
    struct frame f = {columns, rows, 0, 0, moving, mode == EYE ? 16667 : pace};
    const uint32_t *from = sheet.cells;
    if (draw) {
        bool first = !sheet.valid;
        render(&sheet);
        f.pace = mode == EYE ? 16667 : pace;
        if (mode != EYE)
            from = cells;
        if (first || mode == EYE)
            f.count = rows;
        else if (dmg[3] >= dmg[1])
            f.first = dmg[1], f.count = dmg[3] - dmg[1] + 1;
    }
    return send_all(&f, sizeof f) && (!f.count || send_all(from + (size_t)f.first * columns, (size_t)f.count * columns * 4));
}
// Scenes count in steps of 22 ms; tempo stretches a step when fewer are drawn.
static void keep_time(void) {
    static int64_t before;
    static float gap = 22000;
    int64_t t = now();
    float d = t - before;
    gap = !before || d > 250000 ? 22000 : gap + (d - gap) * .3f;
    before = t;
    tempo = fminf(gap / 22000, 2.5f);
    if (mode == EYE || fabsf(tempo - 1) < .1f)
        tempo = 1;
}
int main(int argc, char **argv) {
    if (argc != 2 || !choose(argv[1])) {
        fprintf(stderr, "usage: asciiwm-renderer SCENE\n");
        return 2;
    }
    prctl(PR_SET_PDEATHSIG, SIGTERM);
    if (nice(5) == -1) { /* only a courtesy */ }
    init_font();
    char line[128];
    while (fgets(line, sizeof line, stdin)) {
        int w, h;
        float x, y;
        if (sscanf(line, "S %d %d", &w, &h) == 2) {
            if (w < CW || h < CH || w > 16384 || h > 16384)
                return 2;
            free(sheet.cells);
            sheet = (struct slot){.w = w, .h = h};
            sheet.cells = calloc((size_t)((w + CW - 1) / CW) * ((h + CH - 1) / CH), 4);
            if (!sheet.cells)
                return 1;
            if (!answer(true, true))
                return 0;
        } else if (sheet.cells && sscanf(line, "P %f %f", &x, &y) == 2) {
            keep_time();
            bool moving = aim(sat(x), sat(y));
            if (!answer(moving, moving))
                return 0;
        } else
            return 2;
    }
    return 0;
}
