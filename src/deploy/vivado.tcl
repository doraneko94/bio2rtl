cd [file dirname [file normalize [info script]]]
foreach stage {synthesis place_route timing bitstream} {file delete -force $stage.ok}
file delete -force top.bit
proc complete {stage} {close [open $stage.ok w]}
puts [version]
set target @PART@
if {[llength [get_parts -quiet $target]] != 1} {error "Target unavailable: $target"}
read_verilog -sv [list ../core.sv top.sv]
read_xdc pins.xdc
synth_design -top top -part $target
complete synthesis
opt_design
place_design
route_design
report_route_status -file route.rpt
report_utilization -file utilization.rpt
report_timing_summary -report_unconstrained -file timing.rpt
complete place_route
foreach delay {max min} {
    set path [get_timing_paths -delay_type $delay -max_paths 1]
    if {![llength $path] || [get_property SLACK $path] < 0} {error "Missing or failing $delay timing path"}
}
complete timing
write_bitstream -force top.bit
complete bitstream
