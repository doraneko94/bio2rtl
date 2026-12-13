"""Export one offline report and actual qualified circuit per changed or new example."""
import argparse
from pathlib import Path
from records import model, unseen, read, write
from artifacts import archive
from collect import sha

def publish(q,out):
    out.mkdir(parents=True,exist_ok=True)
    index={}
    # The other existing images retain their earlier public package and have fresh measurements.
    names=[*model.PINS,*unseen.PINS,"programmable_reload_timer","reload_timer_12bit","majority_history_7",
        "serial_limit_alarm","serial_limit_alarm_alt","open_drain_handshake","open_drain_handshake_alt",
        "dual_lane_nonlinear_filter","dual_lane_nonlinear_filter_long"]
    for n in names:
        src=next(p for p in [q/"release"/n,q/"ship"/n] if (p/"results.json").exists())
        cfg=next(p/"sample.toml" for p in [q/k/n for k in ("old-final","final","hold-final")] if (p/"sample.toml").exists())
        files={"sample.toml":cfg}
        for f in ["architecture.svg","report.json","report.html"]:
            files["spec/"+f]=src/"spec"/f
        asic=src/"asic"
        portable=src/"portable" if (src/"portable/core.sv").is_file() else src/"standalone"
        controller="combinational"
        if (q/"sample-shared"/n/"asic/sampled_proof.json").exists():
            asic=q/"sample-shared"/n/"asic"
            shared=next(p for p in [q/"shared"/n,q/"old-shared"/n] if (p/"project.toml").exists())
            portable=shared/"deployment"
            files["asic.toml"]=shared/"project.toml"
            controller="shared"
        files["portable/core.sv"]=portable/"core.sv"
        board=portable/"ulx3s-85"
        if not (board/"top.bit").is_file() and (src/"led-board/ulx3s-85/top.bit").is_file():
            board=src/"led-board/ulx3s-85"
            assert sha(src/"led-board/core.sv")==sha(portable/"core.sv")
        clock=read(board/"route.json",{}).get("fmax",{})
        if (board/"top.bit").is_file() and clock and all(r["achieved"]>=r["constraint"]==25 for r in clock.values()):
            for f in ["pins.lpf","top.sv","top.bit","build.sh"]:
                files["portable/ulx3s-85/"+f]=board/f
        if (asic/"sampled_proof.json").is_file():
            for f in [n+".structural.v","sampled_proof.json","spice/"+n+"_core.spice"]:
                files["asic/"+f]=asic/f
            for f in (asic/"xschem").rglob("*"):
                if f.suffix in (".sym",".sch") or f.name=="xschemrc.bio2rtl":
                    files["asic/xschem/"+str(f.relative_to(asic/"xschem"))]=f
        verified=q/"portable-qualified"/n
        if (verified/"report.json").is_file():
            for f in ["report.json","core.sv"]:files["timing/"+f]=verified/f
            timed_board=q/"timed-board"/n
            routed=read(timed_board/"route.json",{}).get("fmax",{})
            if (timed_board/"top.bit").is_file() and routed and all(
                v["achieved"] >= v["constraint"] == 25 for v in routed.values()
            ):
                for f in ("top.sv","pins.lpf","top.bit","measurements.json"):
                    files["timing/ulx3s-85/"+f]=timed_board/f
        target=out/(n+".zip")
        archive(target,files)
        index[n]=dict(bytes=target.stat().st_size,sha256=sha(target),implementation=controller,
            bitstream=sha(board/"top.bit") if "portable/ulx3s-85/top.bit" in files else None,
            mapped=read(asic/"sampled_proof.json",{}).get("physical_verilog_sha256"))
    write(out/"index.json",index)
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    for key in ("q","out"):p.add_argument(key,type=Path)
    publish(**vars(p.parse_args()))
