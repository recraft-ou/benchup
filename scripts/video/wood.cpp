// Small orthographic software renderer for the planar boards in BenchUp's templates.
// Input per face: a point, two in-plane vectors (xyz in camera space), RGB and
// a stable grain seed. The first vector follows the length of the board.
#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <random>
#include <vector>

using std::clamp;
using std::max;
using std::min;
struct Grain {
    float tex[1024][1024];
    Grain() {
        std::mt19937 rng(52);
        std::normal_distribution<float> normal;
        for (int v = 0; v < 1024; v++) {
            float offset = normal(rng) * 0.013f, scratch = 0;
            for (int u = 0; u < 1024; u++) {
                float w = v + 4 * sinf(u * .009f + v * .018f) + 1.5f * sinf(u * .019f - v * .043f) +
                          8 * sinf(u * .005f + v * .009f);
                float rings = sinf(.5f * w + .7f * sinf(w * .155f));
                scratch = scratch * .94f + .006f * normal(rng);
                tex[v][u] = 1 + .036f * rings + .025f * sinf(w * .12f) + scratch + offset -
                            .05f * powf(max(0.f, rings), 8);
            }
        }
    }
    float sample(float u, float v) {
        int x = int(u) & 1023, y = int(v) & 1023;
        float a = u - int(u), b = v - int(v);
        int i = (x + 1) & 1023, j = (y + 1) & 1023;
        return (tex[y][x] * (1 - a) + tex[y][i] * a) * (1 - b) +
               (tex[j][x] * (1 - a) + tex[j][i] * a) * b;
    }
};

extern "C" void boards(unsigned char *pixels, int width, int height, float *faces, int count) {
    if (width <= 0 || height <= 0 || count <= 0)
        return;
    const auto stride = static_cast<std::size_t>(width);
    std::vector<float> depth;
    if (static_cast<std::size_t>(height) > depth.max_size() / stride)
        return;
    depth.assign(stride * height, -1e6f);
    const auto index = [stride](int x, int y) { return y * stride + x; };
    static Grain grain;
    for (int n = 0; n < count; n++) {
        const float *p = faces + static_cast<std::size_t>(n) * 13;
        const float *a = p + 3, *b = p + 6;
        float det = a[0] * b[1] - b[0] * a[1];
        if (std::abs(det) < .01f)
            continue;
        int x0 = max(0, int(p[0] + min(a[0], 0.f) + min(b[0], 0.f)));
        int x1 = min(width, int(p[0] + max(a[0], 0.f) + max(b[0], 0.f)) + 1);
        int y0 = max(0, int(p[1] + min(a[1], 0.f) + min(b[1], 0.f)));
        int y1 = min(height, int(p[1] + max(a[1], 0.f) + max(b[1], 0.f)) + 1);
        float U = sqrtf(a[0] * a[0] + a[1] * a[1] + a[2] * a[2]);
        float V = sqrtf(b[0] * b[0] + b[1] * b[1] + b[2] * b[2]);
        float dx = std::abs(det) / std::hypot(b[0], b[1]), dy = std::abs(det) / std::hypot(a[0], a[1]);
        for (int y = y0; y < y1; y++)
            for (int x = x0; x < x1; x++) {
                float u = ((x - p[0]) * b[1] - (y - p[1]) * b[0]) / det;
                float v = ((y - p[1]) * a[0] - (x - p[0]) * a[1]) / det;
                if (min(u, v) < 0 || max(u, v) > 1)
                    continue;
                float z = p[2] + u * a[2] + v * b[2];
                const auto k = index(x, y);
                if (z < depth[k])
                    continue;
                depth[k] = z;
                float edge = min(min(u, 1 - u) * dx, min(v, 1 - v) * dy);
                float tone = grain.sample(u * U * .45f + 19 * p[12], v * V * 1.1f + 71 * p[12]);
                tone *= (.96f + .00008f * z + .06f * (1.f - y / float(height)));
                float glint = max(0.f, 1 - std::abs(edge - 1.4f)) * 24;
                if (edge < .8f)
                    tone *= .65f;
                for (int c = 0; c < 3; c++)
                    pixels[3 * k + c] = clamp(p[9 + c] * tone + glint, 0.f, 255.f);
            }
    }
    // A short-range contact shadow where the visible surfaces meet.
    constexpr int offsets[][2] = {{4, 0},   {-4, 0},   {0, 4},    {0, -4},   {8, 8},   {-8, 8},
                                  {8, -8},  {-8, -8},  {19, 2},   {-19, -2}, {2, -19}, {-2, 19},
                                  {22, 22}, {-22, 22}, {22, -22}, {-22, -22}};
    for (int y = 32; y < height - 32; y++)
        for (int x = 32; x < width - 32; x++) {
            const auto k = index(x, y);
            if (depth[k] < -1e5f)
                continue;
            float shade = 1;
            for (auto &o : offsets) {
                float dz = depth[index(x + o[0], y + o[1])] - depth[k];
                if (dz > 0 && dz < 160)
                    shade -= .043f * min(1.f, dz * .07f) * (1 - dz / 160.f);
            }
            for (int c = 0; c < 3; c++)
                pixels[k * 3 + c] *= shade;
        }
}
