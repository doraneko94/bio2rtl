// Product of the exported structural Verilog and the official half-clock relation.
#include "Vcycle_check.h"
#include "verilated_save.h"
#include <algorithm>
#include <array>
#include <fstream>
#include <iostream>
#include <unordered_set>
#include <vector>

class Save final : public VerilatedSerialize {
public:
    std::string bytes;
    void flush() override {
        bytes.append(reinterpret_cast<const char*>(m_bufp), m_cp - m_bufp);
        m_cp = m_bufp;
    }
};

class Load final : public VerilatedDeserialize {
public:
    void rewind(const std::string& bytes) {
        if (bytes.size() + bufferInsertSize() >= bufferSize())
            throw std::runtime_error("snapshot too large");
        m_cp = m_bufp;
        std::memcpy(m_bufp, bytes.data(), bytes.size());
        m_endp = m_bufp + bytes.size();
    }
    void fill() override {
        if (m_cp >= m_endp) throw std::runtime_error("short snapshot");
    }
    bool finished() const { return m_cp == m_endp; }
};

struct Row {
    unsigned pad;
    std::array<size_t, 4> next;
};
struct Node {
    size_t ref, parent;
    unsigned via;
    std::string snapshot;
};

int main(int argc, char** argv) {
    const unsigned choices = argc == 1 ? 4 : std::stoul(argv[1]);
    if (argc > 2 || (choices != 2 && choices != 4)) return 2;
    VerilatedContext ctx;
    Vcycle_check dut(&ctx);
    std::ifstream in("half_clock.txt");
    std::vector<Row> table;
    Row r;
    while (in >> r.pad >> r.next[0] >> r.next[1] >> r.next[2] >> r.next[3])
        table.push_back(r);
    if (!in.eof() || table.empty()) return 2;

    auto pad = [&]() -> unsigned { return dut.oe ? 2 + dut.data : 0; };
    dut.clk = 0;
    dut.gpio = 0;
    dut.chip_reset = 0;
    dut.por = 0;
    dut.eval();
    dut.por = 1;
    dut.eval();
    dut.por = 0;
    dut.eval();
    if (pad() != table[0].pad) {
        std::cerr << "FAIL initial pads\n";
        return 1;
    }

    Save save;
    Load restore;
    std::unordered_set<std::string> seen;
    std::vector<Node> nodes;
    std::vector<bool> covered(table.size());
    auto insert = [&](size_t ref, size_t parent, unsigned via) {
        // Every combinational cell is memoryless. storage includes every DFF Q.
        auto key = std::to_string(ref) + "/" + std::to_string(dut.clk) + "/"
            + std::to_string(dut.gpio) + "/" + std::to_string(dut.chip_reset)
            + "/" + VL_TO_STRING(dut.storage);
        if (seen.insert(std::move(key)).second) {
            save.bytes.clear();
            save << dut;
            save.flush();
            nodes.push_back({ref, parent, via, save.bytes});
        }
        covered.at(ref) = true;
    };
    insert(0, 0, 0);
    for (size_t id = 0; id < nodes.size(); ++id) {
        auto ref = nodes[id].ref;
        for (unsigned x = 0; x < choices; ++x) {
            restore.rewind(nodes[id].snapshot);
            restore >> dut;
            if (!restore.finished()) throw std::runtime_error("incomplete restore");
            dut.gpio = x & 1;
            dut.chip_reset = x >> 1;
            dut.eval();
            unsigned before = pad();
            dut.clk = !dut.clk;
            dut.eval();
            size_t to = table[ref].next[x];
            if (before != table[ref].pad || pad() != table.at(to).pad) {
                std::vector<unsigned> history{x};
                for (auto j = id; j; j = nodes[j].parent)
                    history.push_back(nodes[j].via);
                std::cout << "FAIL " << id << " " << ref << " " << x << " "
                          << table.at(to).pad << " " << pad() << " history";
                for (auto it = history.rbegin(); it != history.rend(); ++it)
                    std::cout << " " << *it;
                std::cout << "\nbefore " << before << " expected " << table[ref].pad << "\n";
                return 1;
            }
            insert(to, id, x);
        }
    }
    if (std::find(covered.begin(), covered.end(), false) != covered.end()) return 2;
    std::cout << "PASS " << nodes.size() << " " << choices * nodes.size()
              << " " << table.size() << "\n";
}
