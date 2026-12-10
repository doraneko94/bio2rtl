# Mapping two stateful cells with shared control

The original IR and observations below reproduce the starting point. The [new reconstruction and evidence](../reconstruction/README.md) use the same machine input.

One six-bit sample x and a shared load signal feed two six-bit registers. Load overwrites both. Otherwise each register independently selects its old value or x according to an unsigned comparison. The frontend represents the comparisons with different operand order and zero-test polarity. For a minimum, selecting x when x<q equals selecting q when q<x, including equality. The corresponding maximum uses the opposite order.

Two declarative cells bind x, q and load, with each q required to be feedback from the register being updated. Their equations replace the priority and comparison cones in the functional netlist. The initialized whole-bank and pad miters cover the shared event and both outputs. A catalog search can map small Boolean cuts to external gates or programmable LUTs, but neither provider implements this six-bit word macro. A whole discrete gate fallback exists separately; its package count and timing status cannot be attributed to the two word cells.

**Question.** How can a word-level macro mapper introduce comparator/slice resources and then pack muxes sharing load signals, with exact old-state feedback, so that packages implementing separate output roots can safely share intermediate comparisons? What boundary and placement constraints are needed for a multi-output cover? Search for *multi-output macrocell technology mapping*, *sequential cut covering*, *datapath binding with shared control*, *register-enable packing*. See [original](program.dis), [cone](input-ir.json), [expected](expected.json) and [actual](actual.json). Related implementation: `functional::select_cover`, `logic_sites::configurations`, `cover::configurations` and `architecture::package_nets`.

[Counterexample to a load wired to old Q](wrong-load.json). The mutation connects the priority-load data port to feedback. The same initialized word circuit and SAT harness reject the changed connection. Reproduce with the functional mutation command in the parent directory.
