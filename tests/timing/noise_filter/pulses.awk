# Exact half-edge numbering starts at one, the first rising edge after APB start.
{ pad[NR-1]=$1; next0[NR-1]=$2; next1[NR-1]=$3 }
function step(x) { state=(x ? next1[state] : next0[state]); edge++ }
function trial(count, offset,    k,capture,boundary,x,expected) {
    state=0; edge=0
    for(k=0;k<=2*n+1;k++) {
        capture=2*(first+k*q-2)-1+offset
        boundary=2*(first+k*q)-1
        while(edge<boundary) {
            x=(k<count && edge+1==capture)
            step(x)
            expected=(edge<2*first-1 ? 0 : 2)
            if(count==n && offset==0 && edge>=2*(first+n*q)-1 && edge<2*(first+2*n*q)-1)
                expected=3
            if(pad[state]!=expected) {
                print "FAIL at half-clock",edge,"pulse count",count,"offset",offset,"pad",pad[state],"expected",expected
                exit 1
            }
        }
    }
    print "PASS",count,"half-clock pulses, capture offset",offset
}
END {
    state=0; edge=0
    while(pad[state+0]==0 && edge<4*q) step(0)
    if(pad[state]!=2 || edge%2!=1) exit 1
    first=(edge+1)/2
    trial(n-1,0); trial(n,0); trial(n,-1); trial(n,1)
}
