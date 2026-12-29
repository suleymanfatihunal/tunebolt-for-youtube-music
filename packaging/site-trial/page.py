# music.youtube.com taklidi: oynatıcının uygulamanın kullandığı yüzü, gerçek bir <video> öğesiyle.
# /watch?v=ID ; ID'ye göre davranır: iyi*, sor* (uyarı+onay), red* (yaş), reklam*, gec* (kendisi başlamaz), devam* (bitince ötekine geçer)
import sys,math,struct,io,wave
from http.server import *
def ton(sn,f):
    b=io.BytesIO(); w=wave.open(b,'wb'); w.setnchannels(1); w.setsampwidth(2); w.setframerate(8000)
    w.writeframes(b''.join(struct.pack('<h',int(6000*math.sin(2*math.pi*f*i/8000))) for i in range(int(sn*8000)))); w.close(); return b.getvalue()
SES={'/uzun.wav':ton(30,440),'/kisa.wav':ton(4,660),'/reklam.wav':ton(2,220)}
SAYFA=r'''<!doctype html><title>Sahte Music</title><body><ytmusic-app></ytmusic-app><ytmusic-player-queue></ytmusic-player-queue>
<div id=soru hidden><p>Bu içerik uygunsuz olabilir</p><button id=devam>Devam et</button></div>
<script>
const id=new URLSearchParams(location.search).get('v')||'', uzun=/uzun/.test(id);
let ad=/^reklam/.test(id), current=id, onay=false, vol=100, muted=false, ended=false;
const v=document.createElement('video'); v.src=ad?'/reklam.wav':uzun?'/uzun.wav':'/kisa.wav';
document.querySelector('ytmusic-player-queue').getState=()=>({player:{adPlaying:ad}});
const kotu=()=>/^red/.test(id)?{status:'AGE_CHECK_REQUIRED',reason:'Hesap uygun degil'}:/^sor/.test(id)&&!onay?{status:'CONTENT_CHECK_REQUIRED',reason:'Uygunsuz olabilir',errorScreen:{playerErrorMessageRenderer:{proceedButton:{}}}}:{status:'OK'};
const oku=()=>{ if(kotu().status==='OK') v.play().catch(()=>{}); };
const p=document.createElement('div'); p.id='movie_player'; window.gunluk=[];
Object.assign(p,{getPlayerState:()=>kotu().status!=='OK'?-1:ended?0:v.readyState<1?-1:v.paused?(v.currentTime?2:5):v.readyState<3?3:1,
 getPlayerResponse:()=>({playabilityStatus:kotu()}),getVideoData:()=>({video_id:current}),getCurrentTime:()=>v.currentTime,getDuration:()=>ad?0:v.duration||0,
 getVolume:()=>vol,setVolume:n=>{vol=n;v.volume=n/100;gunluk.push(['ses',n])},isMuted:()=>muted,unMute:()=>{muted=false},
 playVideo:()=>{gunluk.push(['cal']);oku()},pauseVideo:()=>{gunluk.push(['dur']);v.pause()},seekTo:s=>{gunluk.push(['sar',s]);v.currentTime=s;ended=false}});
v.addEventListener('ended',()=>{ if(ad){ad=false;v.src=uzun?'/uzun.wav':'/kisa.wav';oku()} else if(/^devam/.test(id)){current='baska';v.src='/uzun.wav';oku()} else ended=true});
document.querySelector('ytmusic-app').addEventListener('yt-navigate',e=>{const w=e.detail.endpoint.watchEndpoint;gunluk.push(['gez',w.racyCheckOk]);if(w.racyCheckOk&&w.videoId===id){onay=true;soru.hidden=true;oku()}});
devam.onclick=()=>{onay=true;soru.hidden=true;oku()};
if(/^soroto/.test(id)) setTimeout(()=>devam.click(),3500);
setTimeout(()=>{p.append(v);document.body.append(p);soru.hidden=kotu().status!=='CONTENT_CHECK_REQUIRED';if(!/^gec/.test(id))oku()},400);
</script>'''
class H(BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def log_message(s,*a): pass
    def do_GET(s):
        yol=s.path.split('?')[0]
        if yol=='/watch':
            c=s.headers.get('Cookie',''); sys.stderr.write('CEREZ '+','.join(sorted(x.split('=')[0].strip() for x in c.split(';') if x))+'\n'); sys.stderr.flush()
            b=SAYFA.encode(); s.send_response(200); s.send_header('Content-Type','text/html; charset=utf-8'); s.send_header('Set-Cookie','SIDCC=yeni; Path=/; Secure')
        elif yol in SES:
            d=SES[yol]; r=s.headers.get('Range'); a,z=0,len(d)-1
            if r: x=r[6:].split('-'); a=int(x[0] or 0); z=int(x[1]) if x[1] else z
            b=d[a:z+1]; s.send_response(206 if r else 200); s.send_header('Content-Type','audio/wav'); s.send_header('Accept-Ranges','bytes')
            if r: s.send_header('Content-Range',f'bytes {a}-{z}/{len(d)}')
        else: b=b''; s.send_response(404)
        s.send_header('Content-Length',str(len(b))); s.end_headers()
        try: s.wfile.write(b)
        except OSError: pass
ThreadingHTTPServer(('127.0.0.1',int(sys.argv[1])),H).serve_forever()
