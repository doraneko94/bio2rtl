"""Generate independent machine programs; no expectations are passed to bio2spec."""
import pathlib, re, sys
source = pathlib.Path(sys.argv[1]).read_text()
def save(name, text):
    pathlib.Path(name + ".S").write_text(text)
save("parallel", source)
save("alternate", re.sub(r'\bx(4|5|9)\b', lambda m: {'4':'x11','5':'x12','9':'x13'}[m[1]], source.replace("tick","other_symbol").replace("    or x8, x8, x9", "    or x8, x9, x8")))
save("rising", source.replace("not x8, x7\n    and x8, x8, x3", "not x8, x3\n    and x8, x8, x7"))
save("mixed", source.replace("    andi x3, x7, 3","    not x10, x3\n    and x10, x10, x7\n    andi x3, x7, 3").replace("srli x9, x8, 1","srli x9, x10, 1"))
save("three", source.replace("0x1ff00","0x1fff00").replace("    li x6, 0","    li x11, 0\n    li x6, 0").replace("andi x3, x7, 3","andi x3, x7, 7").replace("    xori x6", "    srli x12, x8, 2\n    andi x12, x12, 1\n    add x11, x11, x12\n    andi x11, x11, 15\n    xori x6").replace("    slli x9, x6, 16","    slli x9, x11, 16\n    or x8, x8, x9\n    slli x9, x6, 20"))
phantom=pathlib.Path("three.S").read_text()
save("phantom",phantom)
save("three",phantom.replace("slli x9, x6, 20","slli x9, x6, 10\n    slli x9, x9, 10"))
save("packed",source.replace("    add x4, x4, x9","    srli x5, x4, 4\n    add x4, x4, x9").replace("    xori x6", "    slli x9, x5, 4\n    or x4, x4, x9\n    xori x6"))
save("unclassified",source.replace("add x5, x5, x9","xor x5, x4, x9"))
save("shifter",source.replace("add x4, x4, x9","slli x4, x4, 1\n    andi x9, x7, 1\n    or x4, x4, x9"))
# Output one full lower word or the top bit of the high word. Unexposed state is
# reported independently of the pads; these tests exercise carry discovery only.
base=""".option norvc
.text
.globl _start
_start:
    li x3,0
    li x4,0
    li x5,0
    li x21,0
    li x8,256
    mv x24,x8
again:
    li x20,0
    mv x7,x21
    not x8,x7
    and x8,x8,x3
    andi x3,x7,1
    andi x8,x8,1
    mv x9,x4
    add x4,x4,x8
"""
end="""    slli x8,x8,8
    mv x21,x8
    beq x0,x0,again
"""
save("word32",base+"    srli x8,x4,31\n"+end)
save("word64",base+"    sltu x9,x4,x9\n    add x5,x5,x9\n    srli x8,x5,31\n"+end)
pwm=""".option norvc
.text
.globl _start
_start:
    li x3,0
    li x21,0
    li x8,768
    mv x24,x8
again:
    li x20,0
    mv x7,x21
    addi x3,x3,1
    andi x3,x3,15
    sltiu x4,x3,4
    sltiu x5,x3,12
    slli x4,x4,8
    slli x5,x5,9
    or x4,x4,x5
    mv x21,x4
    beq x0,x0,again
"""
save("shared_pwm",pwm)
save("different_pwm",pwm.replace("sltiu x5,x3,12","andi x5,x3,7\n    sltiu x5,x5,6"))
# A periodic measurement window controls capture and clear. This program
# exercises preservation of ordering when the observable window is unresolved.
window=""".option norvc
.text
.globl _start
_start:
    li x3,0
    li x4,0
    li x5,0
    li x6,0
    li x21,0
    li x8,3840
    mv x24,x8
again:
    li x20,0
    mv x7,x21
    andi x7,x7,1
    not x9,x3
    and x9,x9,x7
    mv x3,x7
    add x4,x4,x9
    andi x4,x4,15
    addi x5,x5,1
    andi x5,x5,7
    bne x5,x0,emit
    mv x6,x4
    li x4,0
emit:
    slli x8,x6,8
    mv x21,x8
    beq x0,x0,again
"""
save("window",window)
save("aligned_pwm",pwm.replace("li x3,0","li x3,13"))
save("window_falling",window.replace("not x9,x3\n    and x9,x9,x7","not x9,x7\n    and x9,x9,x3"))
four=pathlib.Path("three.S").read_text().replace("0x1fff00","0x1ffff00").replace("li x11, 0","li x14, 0\n    li x11, 0").replace("andi x3, x7, 7","andi x3, x7, 15")
four=four.replace("    xori x6","    srli x12, x8, 3\n    andi x12, x12, 1\n    add x14, x14, x12\n    andi x14, x14, 15\n    xori x6")
save("four",four.replace("slli x9, x6, 10\n    slli x9, x9, 10","slli x9, x14, 10\n    slli x9, x9, 10\n    or x8, x8, x9\n    slli x9, x6, 24"))
save("aligned_different_pwm",pwm.replace("li x3,0","li x3,15").replace("sltiu x5,x3,12","andi x5,x3,7\n    sltiu x5,x5,6"))

# Two separate phase words, different periods and initial phase. Both outputs
# start low and each compare must use the counter belonging to its own word.
save("independent_phases", pwm.replace("li x3,0", "li x3,14\n    li x6,7")
     .replace("sltiu x5,x3,12", "addi x6,x6,1\n    andi x6,x6,7\n    sltiu x5,x6,3"))

# One-tick conditional output on every third sampled falling edge.
save("trigger_pulse", base.replace("mv x9,x4\n", "")
     + """    li x9,3
    bne x4,x9,wait_next
    li x8,1
    li x4,0
    beq x0,x0,publish
wait_next:
    li x8,0
publish:
""" + end)
# Periodic output is a phase tap; PWM goes high on the same edge, for four
# ticks instead of eight. The counter word initially equals one, both pads low.
save("timer_and_pwm", pwm.replace("li x3,0", "li x3,1")
     .replace("sltiu x4,x3,4", "srli x4,x3,3")
     .replace("sltiu x5,x3,12", "addi x5,x3,8\n    andi x5,x5,15\n    sltiu x5,x5,4"))

# Eight separately gated one-bit counters are packed into x4. Each output
# equals its own state bit, and the ninth output is a free-running toggle.
prefix = source.split("    andi x3, x7, 3")[0]
save("nine_workers", prefix + """    andi x3,x7,255
    andi x8,x8,255
    xor x4,x4,x8
    xori x6,x6,1
    slli x8,x4,8
    slli x9,x6,16
    or x8,x8,x9
    mv x21,x8
    beq x0,x0,tick
""")
