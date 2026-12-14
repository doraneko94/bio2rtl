// Exercised after training. Reach the requested old value through the pins.
task pulse(input integer pin);
    begin
        #1; drive[pin] = 1; #1; drive[pin] = 0; #1;
    end
endtask
task operand(input integer word_value);
    integer b;
    begin
        @SET_OPERAND@
    end
endtask
task sweep;
    integer old, delta, sum, expected_pin, b;
    begin
        drive = 0; #1; drive[@RUN@] = 1; #1;
        for (old=0; old<=@MASK@; old=old+1) begin
            if (@MAILBOX@) begin
                operand(old);
                drive[@RUN@] = 0; #1; drive[@RUN@] = 1; #1;
                operand(old ^ @MASK@);
                for (b=@WIDTH@-1; b>=-1; b=b-1) begin
                    expected_pin = b < 0 ? 0 : ((old >> b) & 1);
                    if (@SENSED@ !== expected_pin)
                        $fatal(1,"mailbox word=%d bit=%d",old,b);
                    pulse(@TICK@);
                end
            end else if (@WIDTH@ <= 8 || old==0 || old==@MASK@ || (old & (old+1))==0) begin
                for (delta=0; delta<=@MASK@; delta=delta+1) begin
                    drive[@RUN@] = 0; #1; drive[@RUN@] = 1; #1;
                    operand(old); pulse(@TICK@);
                    operand(delta); pulse(@TICK@);
                    sum = old + delta;
                    expected_pin = @CLAMP@ ? (sum > @MASK@ ? @MASK@ : sum) : sum >> @WIDTH@;
                    if (@SENSED@ !== expected_pin)
                        $fatal(1,"old=%d operand=%d got=%d expected=%d",old,delta,@SENSED@,expected_pin);
                end
            end
        end
    end
endtask
