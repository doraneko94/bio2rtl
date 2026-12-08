# The Yosys 0.9 SMT writer spells a common write enable as a deeply nested
# concat of identical one-bit terms. Z3 4.8 can expand those macro calls
# exponentially. Use SMT repeat only if the entire concat matches exactly.
{
    pos = index($0, "(concat ")
    if (pos) {
        rest = substr($0, pos + 8)
        if (match(rest, /^\(\|[^|]+\| state\)/)) {
            term = substr(rest, 1, RLENGTH)
            expanded = term
            n = 1
            while (length(expanded) < length(rest)) {
                expanded = "(concat " term " " expanded ")"
                n++
                if (index(substr($0, pos), expanded ") ;") == 1) {
                    $0 = substr($0,1,pos-1) "((_ repeat " n ") " term ")" substr($0,pos+length(expanded))
                    break
                }
            }
        }
    }
    print
}
