# Read the reference quotient already proved against the mapped cells.
# Columns are observation and destinations for (GPIO, chip_reset) 00,10,01,11.
{ pad[NR-1]=$1; for (i=0;i<4;i++) dest[NR-1,i]=$(i+2) }
function hold(x,n,  j) { for (j=0;j<n;j++) state=dest[state,x] }
function trace(high,low,phase,  j) {
    state=0; hold(0,boot+512+phase)
    if (pad[state]!=2) exit 1
    for(j=0;j<3;j++){ hold(1,high); hold(0,low) }
    hold(0,512); return pad[state]
}
END {
    for(phase=0;phase<2;phase++){
        short=trace(1,1,phase); slow=trace(256,256,phase)
        print "phase", phase, "three short pulses", short, "three slow pulses", slow
        if(short!=2 || slow!=3) exit 1
        hold(2,16); hold(0,512)
        if(pad[state]!=0) exit 1
    }
}
