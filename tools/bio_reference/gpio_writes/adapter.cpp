#include "Vadapter.h"
int main() {
    Vadapter top;
    for (unsigned s = 0; s < 16; s++) {
        for (unsigned p = 0; p < 16; p++) {
            top.strobe = s;
            top.payload = p;
            top.eval();
            if (top.official != top.lowered) return 1;
        }
    }
    return 0;
}
