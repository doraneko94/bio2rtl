"""Verifier regressions for deadline sampling and top-level Xschem connectivity."""
import sys
import tempfile
import unittest
from pathlib import Path
HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent/'comprehensive'))
from assess import grade_publication
sys.path.insert(0,str(HERE.parent/'practical'))
from xschem import validate

def monitor(events,cycles=30):
    head=['[selftest] ID -> PASS','[clock] core 0 <= fixed div_int=10 div_frac=0 actual=1 Hz',
          f'[run] up to {cycles} cycles','[mon] watching gpio_out','[mon] watching gpio_dir']
    old=dict(gpio_out=0,gpio_dir=0)
    for t,pin,value in events:
        head.append(f'[mon] cyc={t} (0 ps)  {pin}: 0x{old[pin]:08x} -> 0x{value:08x}')
        old[pin]=value
    return '\n'.join(head+[f'[done] sim_time = 300 ps  ({cycles} cycles)'])

class Checks(unittest.TestCase):
    def test_settled_aperture(self):
        def grade(events):
            return grade_publication(monitor(events),[(0,1,1)],10,5,{'status':'PASS'})['status']
        enable=(2,'gpio_dir',1)
        self.assertEqual(grade([enable,(18,'gpio_out',1)]),'PASS')
        for case in [[enable],[enable,(20,'gpio_out',1)],[(12,'gpio_out',1)],
                     [enable,(14,'gpio_out',1),(19,'gpio_out',0)]]:
            self.assertEqual(grade(case),'FAIL')
        # The second input is already present at 15, but the first
        # transaction is still allowed to publish at 18.
        log=monitor([enable,(18,'gpio_out',1),(28,'gpio_out',0)],40)
        result=grade_publication(log,[(1,1,1),(0,0,1)],10,5,{'status':'PASS'})
        self.assertEqual(result['status'],'PASS')
        for stale in [log.replace('div_int=10','div_int=11'),log.replace(' -> 0x00000001',' ???'),
                      log.replace('[mon] watching gpio_dir',''),log.replace('40 cycles','39 cycles')]:
            self.assertEqual(grade_publication(stale,[(1,1,1),(0,0,1)],10,5,{})['status'],'ERROR')

    def test_spice_interface(self):
        lib={'BUF':['A','Y','VP','VN']}
        top='core I A B C H L VDD VSS'
        cells=['Xone I mid VDD VSS BUF','Xtwo mid A VDD VSS BUF']
        ties=['Vportalias0 B A 0','Vportalias1 C A 0','Vportalias2 H VDD 0','Vportalias3 L VSS 0']
        with tempfile.TemporaryDirectory() as td:
            a,b=[Path(td)/n for n in ('ref','export')]
            a.write_text('\n'.join(['.subckt '+top,*cells,*ties,'.ends core']))
            good='\n'.join(['**.subckt '+top,*cells,*ties,'**.ends','.subckt BUF A Y VP VN','.ends'])
            b.write_text(good)
            self.assertEqual(validate(a,b,lib)['checked_terminals'],8)
            for src,dst in [('I A B C','I A A C'),('VDD VSS BUF','VSS VDD BUF'),
                    ('Xtwo mid','Xtwo other'),('I mid','I A'),('B A 0','B A 1'),
                    ('Xone','Xa\nXone'),('**.ends','Xextra I mid VDD VSS BUF\n**.ends'),
                    ('**.ends','Xone I mid VDD VSS BUF\n**.ends'),
                    ('**.ends','Runexpected I A 1\n**.ends'),
                    ('VP VN','VN VP'),('**.ends','* symbol IS MISSING\n**.ends')]:
                b.write_text(good.replace(src,dst,1))
                with self.subTest(src=src,dst=dst),self.assertRaises((AssertionError,ValueError)):
                    validate(a,b,lib)
if __name__=='__main__':unittest.main()
