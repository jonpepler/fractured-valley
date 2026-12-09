# Work order 15: analyses of the steady-check and river dumps (results/wo15/*-percolumn.md, river-n-wo12tables.md).
# own.py: held vs fine storage at measured flow; own2.py: face-law ratios; steep.py: steepest fifth; rivern.py: river columns' n.

# ---- own.py
import sys, math
rows=[]
for l in open(sys.argv[1]):
    v=list(map(int,l.split()))
    c,inter,pool,tv,live,tq,qe,lift,sl=v[:9]; lad=[(v[13+2*k],v[14+2*k]) for k in range(24)]
    rows.append((c,inter,pool,tv,live,tq,qe,lad,sl))
def Vat(lad,q):
    # V at throughflow q by log-log interpolation on the ladder
    pts=[(Q,V) for V,Q in lad if Q>0 and V>0]
    if not pts or q<=0: return 0
    if q<=pts[0][0]: return pts[0][1]*(q/pts[0][0])**0.6
    for (q0,v0),(q1,v1) in zip(pts,pts[1:]):
        if q<=q1:
            t=math.log(q/q0)/math.log(q1/q0); return math.exp(math.log(v0)+t*(math.log(v1)-math.log(v0)))
    return pts[-1][1]*(q/pts[-1][0])**0.6
sel=[r for r in rows if r[1] and not r[2]]
tot=lambda f,S: sum(f(r) for r in S)
print("columns",len(sel))
print("target V at rung: %.0f m3; held %.0f; V(own measured Q) %.0f"%(tot(lambda r:r[3],sel)/1e12,tot(lambda r:r[4],sel)/1e12,tot(lambda r:Vat(r[7],r[6]),sel)/1e12))
sel.sort(key=lambda r:r[5])
n=len(sel)
for q in range(5):
    S=sel[q*n//5:(q+1)*n//5]
    a,b,c=tot(lambda r:r[3],S),tot(lambda r:r[4],S),tot(lambda r:Vat(r[7],r[6]),S)
    print("area fifth %d: target %.0f held %.0f V(meas Q) %.0f  held/Vmeas %+.1f%%  Qmeas/Qt %.2f"%(q+1,a/1e12,b/1e12,c/1e12,100*(b/c-1),tot(lambda r:r[6],S)/tot(lambda r:r[5],S)))
sel.sort(key=lambda r:r[8])
for q in range(5):
    S=sel[q*n//5:(q+1)*n//5]
    a,b,c=tot(lambda r:r[3],S),tot(lambda r:r[4],S),tot(lambda r:Vat(r[7],r[6]),S)
    print("slope fifth %d: target %.0f held %.0f V(meas Q) %.0f  held/Vmeas %+.1f%%  Qmeas/Qt %.2f"%(q+1,a/1e12,b/1e12,c/1e12,100*(b/c-1),tot(lambda r:r[6],S)/tot(lambda r:r[5],S)))

# ---- own2.py
import sys, math
rows=[]
for l in open(sys.argv[1]):
    v=list(map(int,l.split()))
    c,inter,pool,tv,live,tq,qe,lift,sl,qd,qs,nn,dep=v[:13]
    rows.append(dict(c=c,i=inter,p=pool,tv=tv,live=live,tq=tq,qe=qe*1000,sl=sl,qd=qd,qs=qs,n=nn,dep=dep))
# qe was µg/s? q_at is µg/s; qe computed as mass*1000/ms -> µg/s already
for r in rows: r['qe']//=1000
S=[r for r in rows if r['i'] and not r['p']]
S.sort(key=lambda r:r['sl'])
n=len(S)
print("slope fifth: measured Q, derivation law at level (ground drop), (surface drop); n median; depth median")
for q in range(5):
    T=S[q*n//5:(q+1)*n//5]
    sm=lambda k: sum(r[k] for r in T)
    ns=sorted(r['n'] for r in T); ds=sorted(r['dep'] for r in T)
    print(q+1, "%.0f %.0f %.0f l/s  ratio ground %.2f surface %.2f  n50 %d dep50 %d um"%(sm('qe')/1e9, sm('qd')/1e9, sm('qs')/1e9, sm('qd')/sm('qe'), sm('qs')/sm('qe'), ns[len(ns)//2], ds[len(ds)//2]))

# ---- steep.py
import sys
rows=[]
for l in open(sys.argv[1]):
    v=list(map(int,l.split())); c,inter,pool,tv,live,tq,qe,lift,sl,qd,qs,nn,dep=v[:13]
    rows.append(dict(c=c,i=inter,p=pool,tv=tv,live=live,tq=tq,qe=qe,sl=sl,qd=qd,n=nn,dep=dep))
S=[r for r in rows if r['i'] and not r['p']]
S.sort(key=lambda r:r['sl']); top=S[4*len(S)//5:]
top.sort(key=lambda r:-r['qd'])
ex=sum(r['live']-r['tv'] for r in top); k=len(top)//20; ex5=sum(r['live']-r['tv'] for r in top[:k])
print("steepest fifth: excess over target %.0f m3; in its %d columns with the largest law flow (top 5 %%): %.0f m3"%(ex/1e12,k,ex5/1e12))
sl=[r['sl']/128000 for r in top[:k]]; q=[r['qe']/1e12 for r in top[:k]]
print("  those columns: block slope (over two columns) %.0f-%.0f %%, measured throughflow %.2f-%.2f m3/s"%(min(sl),max(sl),min(q),max(q)))

# ---- rivern.py
import sys
rx=[tuple(map(int,l.split())) for l in open(sys.argv[2])]
s=16;n=160
L=[l.split() for l in open(sys.argv[1])]
ch=[]
for c in range(n*n):
    i,j=c%n,c//n; xc=(i*s+s/2)*0.4; xr=rx[j*s+s//2][0]*0.1
    if abs(xc-xr)<10: ch.append((int(L[c][0]),int(L[c][1]),int(L[c][2])))
wet=[r for r in ch if r[1]>100000]
ns=sorted(r[2] for r in wet)
print("6.4 m columns within 10 m of the river's centre line holding > 10 cm: %d; n (thousandths) at their level: median %d, p90 %d, max %d; %d of them above 1 000"%(len(wet),ns[len(ns)//2],ns[9*len(ns)//10],ns[-1],sum(1 for x in ns if x>1000)))
