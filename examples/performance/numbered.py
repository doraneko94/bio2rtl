"""Instantiate independent physical DIP models from allocated numbered terminals."""

def instances(cfg,output_mask,mutation=None):
    def wire(value):
        if value.startswith('GPIO'):
            pin=int(value[4:])
            return ('sensed' if output_mask>>pin&1 else 'drive')+f'[{pin}]'
        return {'GND':"1'b0",'3V3':"1'b1",'NC':''}.get(value,value)
    stmts=[]
    for index,p in enumerate(cfg['assignments']):
        nets={int(k):n for k,n in p['pins'].items()}
        if mutation and index==mutation[0]:
            for k,n in mutation[1].items(): nets[k]=n
        assert set(nets)==set(range(1,max(nets)+1))
        stmts.append(f'{p["device"]} u{index}('+','.join(wire(nets[k]) for k in sorted(nets))+');')
    return '\n'.join(stmts)
