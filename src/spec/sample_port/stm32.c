// STM32G031K8, fresh reset with the default HSI16, AHB/APB dividers of one.
// Integrate with the vendor startup and CMSIS device headers.
#include "stm32g031xx.h"
#include "update.c"
#include "wiring.h"
__attribute__((used,noinline,flatten))
void bio_service_work(uint32_t modes) {
    TIM3->SR = 0;
    uint32_t pads = GPIOA->IDR;
    uint32_t value = output_wires(bio_output());
    GPIOA->BSRR = value | ((OUTPUT_MASK & ~value) << 16);
    GPIOA->MODER = modes;
    bio_step(input_wires(pads));
}
int main(void) {
    __disable_irq();
    RCC->IOPENR |= RCC_IOPENR_GPIOAEN;
    (void) RCC->IOPENR;
    RCC->APBENR1 |= RCC_APBENR1_TIM3EN;
    (void) RCC->APBENR1;
    uint32_t inputs = GPIOA->MODER;
    uint32_t outputs = 0;
    for (unsigned p = 0; p < 8; ++p) {
        if ((INPUT_MASK | OUTPUT_MASK) & (1u << p)) inputs &= ~(3u << (p*2));
        if (OUTPUT_MASK & (1u << p)) outputs |= 1u << (p*2);
    }
    GPIOA->MODER = inputs;
    TIM3->PSC = 0;
    TIM3->ARR = SAMPLE_COUNTS - 1;
    TIM3->EGR = TIM_EGR_UG;
    TIM3->SR = 0;
    TIM3->CR1 = TIM_CR1_CEN;
    for (;;) {
        while (!(TIM3->SR & TIM_SR_UIF)) {}
        bio_service_work(inputs | outputs);
    }
}
