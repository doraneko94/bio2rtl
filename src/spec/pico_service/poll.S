.syntax unified
.thumb
.section .time_critical.bio_poll,"ax",%progbits
.global bio_poll
.type bio_poll,%function
.thumb_func
bio_poll:
    mov r4, r0              // SysTick CSR. No return to startup.
1:  ldr r0, [r4]            // Reading COUNTFLAG acknowledges the wrap.
    lsls r0, r0, #15
    bpl 1b
    bl bio_service_work
    b 1b
.size bio_poll, .-bio_poll
