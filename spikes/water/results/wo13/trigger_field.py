M=(1<<64)-1
def mix64(z):
    z=(z+0x9E3779B97F4A7C15)&M
    z=((z^(z>>30))*0xBF58476D1CE4E5B9)&M
    z=((z^(z>>27))*0x94D049BB133111EB)&M
    return z^(z>>31)
def td(a,b): q=abs(a)//abs(b); return q if (a>=0)==(b>0) else -q
def node(seed,i,j,w):
    h=mix64(seed ^ mix64(((i&M)*0x1F1F1F1F)&M ^ mix64((j&M) ^ mix64((w&M)^0x5EED))))
    return h%2001-1000
def wt(f,s): return td(f*f*(3000-2*f),1000000) if s else f
def eta(seed,x,y,w,L,s):
    i,j=x//L,y//L; fx=wt((x%L)*1000//L,s); fy=wt((y%L)*1000//L,s)
    a=node(seed,i,j,w)*(1000-fx)+node(seed,i+1,j,w)*fx
    b=node(seed,i,j+1,w)*(1000-fx)+node(seed,i+1,j+1,w)*fx
    return td(a*(1000-fy)+b*fy,1000000)
import statistics as st
L=1600000; d=409600; n=40
for s in (True,False):
    laps=[];etas=[]
    for seed in (1,2,3):
      for w in range(60,66):
        E=[[eta(seed,i*d+d//2,j*d+d//2,w,L,s) for i in range(n)] for j in range(n)]
        for j in range(1,n-1):
          for i in range(1,n-1):
            laps.append(abs(4*E[j][i]-E[j][i-1]-E[j][i+1]-E[j-1][i]-E[j+1][i])/4)  # eta - mean nbrs
        etas+= [v for r in E for v in r]
    lap4=[4*v for v in laps]
    for name,arr in (('eta-mean',laps),('4*(eta-mean)',lap4)):
        a=sorted(arr); print(s,name,'rms',(sum(v*v for v in a)/len(a))**.5,'p99',a[int(.99*len(a))],'frac<20',sum(v<20 for v in a)/len(a))
    print('eta sd',st.pstdev(etas))
