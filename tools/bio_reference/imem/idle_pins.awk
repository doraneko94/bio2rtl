# Check all exported pin changes, including APB cycles the simulator's run monitor skips.
$1=="$scope" { if (++depth==1) root=$3; next }
$1=="$upscope" { --depth; next }
$1=="$var" && depth==1 && root=="TOP" {
    if (($5=="gpio_out" || $5=="gpio_dir") && $3==32) pin[$4]=$5
    if ($5=="fclk" && $3==1) clk=$4
    if ($5=="resetn" && $3==1) reset=$4
    next
}
$1=="$enddefinitions" { data=1; next }
data && substr($1,1,1)=="#" { last=substr($1,2); next }
data && $2 in pin {
    if ($1 !~ /^b0+$/) bad=1
    seen[pin[$2]]++
}
data && substr($1,2)==clk && substr($1,1,1)=="1" { rises++ }
data && substr($1,2)==reset {
    if ($1=="0" reset) in_reset=1
    if (in_reset && $1=="1" reset) released=1
}
END {
    if (bad || !seen["gpio_out"] || !seen["gpio_dir"] || !released || rises<4096 || !last) exit 1
    printf "{\"status\":\"PASS\",\"fclk_rising_edges\":%d,\"last_vcd_tick\":%s,\"gpio_out_all_zero\":true,\"gpio_dir_all_zero\":true}\n",rises,last
}
