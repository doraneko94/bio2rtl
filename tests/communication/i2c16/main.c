#include "bio.h"

enum { ADDRESS, POINTER, WRITE_DATA, READ_DATA, IDLE };
#define BUS_SDA (1u << 17)
#define BUS_SCL (1u << 16)
#define PORTS 0xffffu

static unsigned replace_byte(unsigned word, unsigned reg, unsigned byte) {
    unsigned shift = (reg & 1) * 8;
    return (word & ~(255u << shift)) | (byte << shift);
}
static unsigned output_byte(unsigned reg, unsigned direction, unsigned latch, unsigned pins) {
    unsigned word = reg < 2 ? direction : reg < 4 ? latch : pins;
    return (word >> (8 * (reg & 1))) & 255;
}
static unsigned following(unsigned reg) { return reg == 5 ? 0 : reg + 1; }
static void send_bit(unsigned bit) {
    if (bit) set_input_pins(BUS_SDA); else set_output_pins(BUS_SDA);
}

void main(void) {
    unsigned direction = 0, latch = 0, reg = 0;
    unsigned mode = IDLE, next = IDLE, count = 0, byte = 0;
    set_input_pins(BUS_SCL | BUS_SDA | PORTS);
    write_gpio_pins(0); // The SDA data latch stays low, including when released.
    unsigned prev;
    do { prev = read_gpio_pins(); } while ((prev & (BUS_SDA | BUS_SCL)) != (BUS_SDA | BUS_SCL));
    for (;;) {
        unsigned pins = read_gpio_pins(), scl = pins & BUS_SCL, sda = !!(pins & BUS_SDA);
        if (scl && (prev & BUS_SCL) && ((pins ^ prev) & BUS_SDA)) {
            mode = sda ? IDLE : ADDRESS;
            set_input_pins(BUS_SDA);
            byte = count = 0;
        } else if (mode != IDLE && ((pins ^ prev) & BUS_SCL)) {
            if (scl) {
                if (count == 8) {
                    count = 9;
                    if (mode == READ_DATA) next = sda ? IDLE : READ_DATA;
                } else {
                    if (mode != READ_DATA) byte = ((byte << 1) | sda) & 255;
                    if (++count == 8) {
                        if (mode == ADDRESS)
                            next = (byte >> 1) != 0x42 ? IDLE : (byte & 1) ? READ_DATA : POINTER;
                        else if (mode == POINTER) {
                            next = byte < 6 ? WRITE_DATA : IDLE;
                            if (byte < 6) reg = byte;
                        } else if (mode == WRITE_DATA) {
                            next = reg < 4 ? WRITE_DATA : IDLE;
                            if (reg < 2) {
                                direction = replace_byte(direction, reg, byte);
                                set_input_pins(PORTS & ~direction);
                                set_output_pins(direction);
                            } else if (reg < 4) {
                                latch = replace_byte(latch, reg, byte);
                                write_gpio_pins(latch);
                            }
                            if (reg < 4) reg = following(reg);
                        }
                    }
                }
            } else if (count == 9) {
                if (mode == READ_DATA) reg = following(reg);
                mode = next;
                count = 0;
                byte = mode == READ_DATA ? output_byte(reg,direction,latch,pins) : 0;
                send_bit(mode != READ_DATA || (byte & 128));
            } else if (count == 8) {
                send_bit(mode == READ_DATA || next == IDLE);
            } else if (mode == READ_DATA) {
                send_bit(byte & (128u >> count));
            }
        }
        prev = pins;
    }
}
