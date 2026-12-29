# Sound of the launch film: music made here from sine waves and noise (so it belongs to
# nobody else), the voices, and small effects. Run it in the folder with silent.mp4 and voice/.
import numpy as np, soundfile as sf, subprocess
SR=48000; DUR=53; N=SR*DUR; rng=np.random.default_rng(5)
t=lambda d:np.arange(int(d*SR))/SR
def put(b,x,at,g=1,pan=0):
    i=int(round(at*SR)); x=x[:max(0,N-i)]
    b[i:i+len(x)]+=np.stack([x*np.cos((pan+1)*np.pi/4),x*np.sin((pan+1)*np.pi/4)],1)*1.2*g
def band(x,lo,hi):
    X=np.fft.rfft(x); f=np.fft.rfftfreq(len(x),1/SR)+1e-9; return np.fft.irfft(X*(1/(1+(f/hi)**4))*((f/lo)**4/(1+(f/lo)**4)),len(x))
hz=lambda n:440*2**((n-69)/12)
def saw(f,d,n=14): x=t(d); return sum(np.sin(2*np.pi*f*k*x+k)/k for k in range(1,n) if f*k<11000)*.5
def pad(ns,d):
    x=t(d); return band(sum(saw(hz(n)*q,d,9) for n in ns for q in(.996,1.005)),60,850)*np.minimum(1,x*1.2)*np.minimum(1,(d-x)*1.4)
def bell(n,d=1.6): x=t(d); return (np.sin(2*np.pi*hz(n)*x)+.35*np.sin(2*np.pi*hz(n)*2.01*x)*np.exp(-x*5))*np.exp(-x*3.4)*np.minimum(1,x*400)
def kick(): x=t(.34); return np.sin(2*np.pi*(45*x+1.1*(1-np.exp(-x*36))))*np.exp(-x*10)
def hat(): x=t(.06); return band(rng.normal(0,1,len(x)),7500,18000)*np.exp(-x*65)*.5
def clap(): x=t(.2); return band(rng.normal(0,1,len(x)),1100,9000)*np.exp(-x*23)*.4
def bass(n,d=.24): x=t(d); return band(saw(hz(n),d,8),30,380)*np.minimum(1,x*200)*np.minimum(1,(d-x)*60)
def whoosh(d,up=False): x=t(d); return band(rng.normal(0,1,len(x)),300,3400)*(np.sin(np.pi*(x/d)**(2 if up else .7)))**2
def boom(): x=t(1.6); return np.sin(2*np.pi*(38*x+1.2*(1-np.exp(-x*11))))*np.exp(-x*2.8)
chords=[[57,60,64,71],[53,57,60,67],[48,55,64,67],[55,59,62,69]]; roots=[33,29,36,31]
mus=np.zeros((N,2)); START=2.0
for bar in range(25):
    s=START+bar*2; c=chords[bar%4]; r=roots[bar%4]
    put(mus,pad(c,2.7),s,.10)
    for k in range(16):
        b=s+k*.125
        if 27<=b<43.5:
            if k%4==0: put(mus,kick(),b,.55)
            if k%8==4: put(mus,clap(),b,.32,.1)
            if k%4: put(mus,hat(),b,.13,(-.3,.3)[k%2])
            if k%2==0 and k%4: put(mus,bass(r),b,.42)
        if k in((0,6,10) if s<27 else (0,3,6,10,13)) and b<50: put(mus,bell(c[(k+bar)%4]+12),b,.05 if s<27 or s>=44 else .075,(-.5,.5)[k%4//2])
put(mus,pad([45,57,60,64,72],4.5),48.4,.12)
fx=np.zeros((N,2))
put(fx,boom(),2.3,.8); put(fx,whoosh(1.6),2.0,.35); put(fx,whoosh(.5,True),3.0,.14)
for at in(8.4,): put(fx,whoosh(.45),at-.1,.28); put(fx,bell(76,1.2),at+.2,.16); put(fx,bell(83,1.2),at+.32,.13)
for at in(10.7,16.6,23.1): put(fx,bell(88,.5),at,.07)
put(fx,whoosh(.5,True),26.5,.22); put(fx,bell(71,1),26.6,.09); put(fx,whoosh(.45),14.6,.3)
for at,g in((27.0,.25),(28.85,.18),(31.1,.3),(33.9,.42),(37.2,.3),(37.9,.25),(41.0,.35)): put(fx,whoosh(.6),at,g)
for at,g in[(35.1+.2*i,.5) for i in range(4)]+[(m,.16) for m in(27.7,27.95,28.2,28.45,28.7,29.4,29.7,30.0)]: x=t(.03); put(fx,band(rng.normal(0,1,len(x)),1500,7000)*np.exp(-x*160),at,g)
for n,at in((64,41.15),(71,41.3)): put(fx,bell(n,1.6),at,.12)
for at in(38.4,39.1,39.8,40.5): put(fx,bell(81,.7),at,.12)
put(fx,boom(),44.2,.7); put(fx,whoosh(1.2),43.7,.3)
vo=np.zeros((N,2)); duck=np.zeros(N)
for n,at in(("n1",.5),("n2",3.6),("u1",7.0),("j1",8.7),("u2",11.0),("j2",14.3),("u3",17.3),("j3",19.6),("u4",23.4),("j4",24.9),("n3",27.4),("n4",31.6),("n5",34.4),("n6",38.9),("n7",44.4),("n8",49.3)):
    a,sr=sf.read(f"voice/{n}.wav"); a=a.mean(1) if a.ndim>1 else a
    a=band(np.interp(np.arange(0,len(a)/sr,1/SR),np.arange(len(a))/sr,a),80,15000)
    a=a/np.sqrt(np.mean(a[np.abs(a)>.02]**2))*.15
    if n[0]=="j":
        for d,g in((.031,.16),(.057,.1),(.093,.06)): e=np.zeros(len(a)); e[int(d*SR):]=a[:-int(d*SR)]; a=a+e*g
    put(vo,a,at,.84,-.12 if n[0]=="u" else 0); duck[int(at*SR):int(at*SR)+len(a)]=1
k=np.ones(int(.2*SR)); duck=np.convolve(duck,k/len(k),'same')
tot=mus*(1-.6*duck)[:,None]*1.15+vo+fx*.8
end=np.minimum(1,(DUR-np.arange(N)/SR)/1.6); tot*=end[:,None]
tot=np.tanh(tot*1.05); tot*=.93/np.abs(tot).max(); sf.write("sound.wav",tot,SR,subtype="PCM_16")
subprocess.run(["ffmpeg","-y","-loglevel","error","-i","silent.mp4","-i","sound.wav","-c:v","copy","-af","loudnorm=I=-15:TP=-1.5:LRA=9","-c:a","aac","-b:a","192k","-ar","48000","-movflags","+faststart","-shortest","Lucidesk-launch.mp4"],check=True)
