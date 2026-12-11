// Independent sample-step reference for the additional two-contact input.
#include <stdint.h>
const uint32_t reference_mask = 3u << 12;
uint32_t reference_step(uint32_t pads) {
    static uint32_t count;
    count = pads & 4 ? 0 : (count + ((pads ^ (pads >> 1)) & 1)) & 3;
    return count << 12;
}
