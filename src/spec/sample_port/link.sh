#!/usr/bin/env bash
# The caller supplies Arm GCC, AVR GCC and the unpacked vendor packs.
set -euo pipefail
dir=$(realpath "$1")
packs=$(realpath "$2")
scripts=$(cd "$(dirname "$0")" && pwd)
device=$3
dir="$dir/port-$device"
if [[ "$device" == AVR32DA28 ]]; then
    avr-gcc -mmcu=avr32da28 "-B$packs/avr-dfp/gcc/dev/avr32da28/" -I"$packs/avr-dfp/include" -O3 -funroll-loops -Wl,-Map,"$dir/service.map" "$dir/main.c" -o "$dir/service.elf"
    avr-objcopy -O ihex -R .eeprom "$dir/service.elf" "$dir/service.hex"
    avr-objdump -d --no-show-raw-insn "$dir/service.elf" >"$dir/service.dis"
elif [[ "$device" == STM32G031K8 ]]; then
    # The vendor reset calls the constructors hook even for C images. The linker
    # assertion prevents linking any constructor that would require the C runtime.
    echo 'void __libc_init_array(void) {}' >"$dir/freestanding.c"
    arm-none-eabi-gcc -mcpu=cortex-m0plus -mthumb -Os -ffunction-sections -fdata-sections -DSTM32G031xx \
      -I"$packs/stm/Include" -I"$packs/cmsis/CMSIS/Core/Include" \
      -nostdlib -Wl,--gc-sections,-Map,"$dir/service.map" -T"$scripts/stm32.ld" \
      "$packs/stm/Source/Templates/gcc/startup_stm32g031xx.s" "$packs/stm/Source/Templates/system_stm32g0xx.c" \
      "$dir/freestanding.c" "$dir/main.c" -lgcc -o "$dir/service.elf"
    arm-none-eabi-objcopy -O binary "$dir/service.elf" "$dir/service.bin"
    arm-none-eabi-objdump -d --no-show-raw-insn "$dir/service.elf" >"$dir/service.dis"
else
    exit 2
fi
