"""端到端測試：產生素材、啟動 release 版、驗證掃描／搬移認回／預覽／安全限制。

    cargo build --release && python tests/e2e.py
需要 ffmpeg。所有資料都在暫存資料夾，不會碰到正式資料庫。
"""
import atexit,json,os,shutil,struct,subprocess,sys,tempfile,time,urllib.error,urllib.parse,urllib.request
sys.stdout.reconfigure(encoding='utf-8')
PORT=8098; B=f'http://127.0.0.1:{PORT}'
T=tempfile.mkdtemp(prefix='asset-library-'); d=L=T+'/lib'
def ff(out,*src): subprocess.run(['ffmpeg','-v','error','-y',*sum((['-f','lavfi','-i',s] for s in src if not s.startswith('-')),[]),*[x for s in src if s.startswith('-') for x in s.split()],L+'/'+out],check=True)
for x in ('攝影/海邊日落','影片','音訊','設計','3D','壞檔','node_modules/x'): os.makedirs(f'{L}/{x}')
one='-frames:v 1'
ff('攝影/海邊日落/IMG_2.jpg','testsrc2=s=6000x4000',one); ff('攝影/海邊日落/IMG_10.png','testsrc=s=1600x1200',one)
ff('攝影/碎形.tiff','mandelbrot=s=1600x1200',one); ff('攝影/a.webp','testsrc2=s=800x600',one); ff('攝影/b.exr','testsrc=s=640x480',one); ff('攝影/c.tga','testsrc=s=640x480',one)
ff('影片/h264.mp4','testsrc2=s=1280x720:d=8','sine=440:d=8','-c:v libx264 -pix_fmt yuv420p -c:a aac'); ff('影片/短.webm','testsrc2=s=720x1280:d=0.1','-c:v libvpx-vp9')
ff('音訊/tone.wav','sine=440:d=12'); ff('音訊/tone.mp3','sine=880:d=5')
open(L+'/設計/logo.svg','w').write('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 100"><circle cx="50" cy="50" r="40"/></svg>')
open(L+'/壞檔/broken.jpg','w').write('not an image'); open(L+'/壞檔/empty.png','w').close(); open(L+'/壞檔/bad.psd','w').write('x')
open(L+'/壞檔/cut.mp4','wb').write(open(L+'/影片/h264.mp4','rb').read(3000))
shutil.copy(L+'/攝影/a.webp',L+'/node_modules/x/skip.webp'); open(L+'/3D/cube.obj','w').write('v 0 0 0'); open(L+'/說明.txt','w').write('hi')
w,h=300,200
px=bytes(x%256 for y in range(h) for x in range(w))
open(d+'/設計/海報.psd','wb').write(b'8BPS'+struct.pack('>H6xHIIHH',1,3,h,w,8,3)+struct.pack('>III',0,0,0)+b'\0\0'+px+bytes([90])*(w*h)+px[::-1])
objs=[b'<</Type/Catalog/Pages 2 0 R>>',b'<</Type/Pages/Kids[3 0 R]/Count 1>>',b'<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 400]/Contents 4 0 R>>',b'<</Length 40>>stream\n1 0 0 rg 50 50 200 300 re f              \nendstream']
o=b'%PDF-1.4\n';off=[]
for i,b in enumerate(objs,1): off.append(len(o)); o+=b'%d 0 obj'%i+b+b'endobj\n'
x=len(o); o+=b'xref\n0 5\n0000000000 65535 f \n'+b''.join(b'%010d 00000 n \n'%k for k in off)+b'trailer<</Size 5/Root 1 0 R>>\nstartxref\n%d\n%%%%EOF'%x
open(d+'/設計/型錄.pdf','wb').write(o); open(d+'/設計/圖示.ai','wb').write(o)

exe=os.path.join(os.path.dirname(__file__),'..','target','release','asset-library')
# 設定 E2E_EXE 可改測桌面版或發行檔（桌面版會加上 --hidden，不開視窗）
exe=os.environ.get('E2E_EXE',exe); extra=['--hidden'] if 'desktop' in os.path.basename(exe) else []
srv=subprocess.Popen([exe,*extra,'--data-dir',T+'/data','--port',str(PORT)],stderr=subprocess.DEVNULL)
def stop(): srv.kill(); srv.wait(); shutil.rmtree(T,ignore_errors=True)
atexit.register(stop); time.sleep(2)
def call(p,m='GET',b=None,h=None,raw=False):
    H={'x-asset-library':'1','content-type':'application/json'} if h is None else h
    r=urllib.request.Request(B+urllib.parse.quote(p,safe='/?=&%,'),method=m,headers=H,data=None if b is None else json.dumps(b).encode())
    try:
        with urllib.request.urlopen(r) as x: d=x.read(); return x.status,(d if raw else json.loads(d)),x.headers
    except urllib.error.HTTPError as e: return e.code,e.read().decode(),e.headers
ok=0
def t(n,c,x=''):
    global ok
    print(('PASS ' if c else 'FAIL ')+n, '' if c else x); ok+=not c
def idle(s=40):
    e=time.time()+s
    while time.time()<e:
        st=call('/api/status')[1]
        if not st['scans'] and not st['pending']: return
        time.sleep(.3)
    print('TIMEOUT',st)
def lst(**k): return call('/api/assets?'+urllib.parse.urlencode(k))[1]
def until(f,s=15):
    e=time.time()+s
    while time.time()<e:
        if f(): return True
        time.sleep(.4)
    return False
s,r,_=call('/api/sources','POST',{'path':L}); t('新增來源',s==200,r); sid=r['id']
idle()
a=lst(sort='name',asc='true'); print('總數',a['total'])
for i in a['items']: print('  ',i['name'],i['kind'],'thumb',i['thumb'],i['width'],i['height'],i['duration'])
by={i['name']:i for i in a['items']}
bad={'broken.jpg','empty.png','cut.mp4','bad.psd'}
t('壞檔只影響自己',all((i['thumb']==3)==(n in bad) for n,i in by.items()),[n for n,i in by.items() if (i['thumb']==3)!=(n in bad)])
t('忽略 node_modules 與非素材','skip.webp' not in by and '說明.txt' not in by)
n=[i['name'] for i in a['items']]; t('自然排序',n.index('IMG_2.jpg')<n.index('IMG_10.png'))
t('搜尋兩字中文資料夾',lst(q='日落')['total']==2)
t('類型篩選',lst(kind='audio')['total']==2)
ID=by['IMG_2.jpg']['id']
t('加標籤評分備註',call('/api/assets/batch','POST',{'ids':[ID],'add_tags':['夏天','測試'],'rating':4,'note':'封面候選'})[0]==200)
t('搜尋標籤與備註',lst(q='夏天')['total']==1 and lst(q='候選')['total']==1 and lst(rating=4)['total']==1)
r=call('/api/assets/batch','POST',{'ids':[ID],'rating':2})[1]; t('評分回傳舊值可復原',r['ratings_before']=={'4':[ID]},r); call('/api/assets/batch','POST',{'ids':[ID],'rating':4})
o=by['IMG_10.png']['id']; call('/api/assets/batch','POST',{'ids':[o],'add_tags':['夏日','測試']})
t('選取項目的標籤與數量',{x['name']:x['count'] for x in call('/api/assets/tags','POST',{'ids':[ID,o]})[1]}=={'測試':2,'夏天':1,'夏日':1})
T_={x['name']:x['id'] for x in call('/api/facets')[1]['tags']}
t('標籤改成既有名稱要先確認',call(f"/api/tags/{T_['夏日']}",'PATCH',{'name':'夏天'})[0]==409 and lst(tags=T_['夏日'])['total']==1)
t('同意後合併標籤',call(f"/api/tags/{T_['夏日']}",'PATCH',{'name':'夏天','merge':True})[0]==200 and lst(tags=T_['夏天'])['total']==2)
call('/api/assets/batch','POST',{'ids':[o],'remove_tags':[T_['夏天'],T_['測試']]})
c=call('/api/collections','POST',{'name':'專案甲'})[1]['id']; call('/api/assets/batch','POST',{'ids':[ID],'add_to':c})
t('收藏集',lst(collection=c)['total']==1)
t('同名收藏集被拒',call('/api/collections','POST',{'name':'專案甲'})[0]==400)
t('重疊來源被拒',call('/api/sources','POST',{'path':L+'/影片'})[0]==400)
# 監看
os.makedirs(L+'/搬家',exist_ok=True); src=L+'/攝影/海邊日落/IMG_2.jpg'; shutil.move(src,L+'/搬家/封面.jpg')
t('搬移後認回並保留標籤',until(lambda: (lambda r:r['total']==1 and r['items'][0]['id']==ID and r['items'][0]['name']=='封面.jpg')(lst(q='夏天'))),lst(q='夏天'))
d=call(f'/api/assets/{ID}')[1]; t('收藏集與評分仍在',d['rating']==4 and d['collections'][0]['name']=='專案甲' and d['note']=='封面候選',d)
os.rename(L+'/攝影',L+'/照片'); t('整個資料夾改名',until(lambda: lst(source=sid,folder='照片')['total']==5 and lst(source=sid,folder='攝影')['total']==0),lst(source=sid,folder='照片')['total'])
open(L+'/新增.svg','w').write('<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><rect width="5" height="5"/></svg>'); t('新檔自動出現',until(lambda: lst(q='新增')['total']==1))
idle(); os.remove(L+'/新增.svg'); t('刪除標為遺失',until(lambda: lst(view='missing')['total']==1))
mid=lst(view='missing')['items'][0]['id']; t('移除遺失紀錄',call('/api/assets/forget','POST',{'ids':[mid,ID]})[1]=={'removed':1})
idle()
# 檔案與預覽
v=by['h264.mp4']['id']; s,b,h=call(f'/api/assets/{v}/file',h={'Range':'bytes=0-99'},raw=True); t('影片分段讀取',s==206 and len(b)==100)
for nm in ('海報.psd','b.exr','碎形.tiff','型錄.pdf','圖示.ai'):
    s,b,h=call(f"/api/assets/{by[nm]['id']}/preview",raw=True); t('大圖預覽 '+nm,s==200 and b[:4]==b'RIFF',b[:200])
# 安全
t('跨站 GET 被擋',call('/api/assets',h={'Sec-Fetch-Site':'cross-site'})[0]==403)
t('同機其他埠被擋',call('/api/assets',h={'Sec-Fetch-Site':'same-site'})[0]==403)
t('DNS rebinding 被擋',call('/api/assets',h={'Host':'evil.example'})[0]==403)
t('無標頭的寫入被擋',call('/api/assets/retry','POST',{},h={'content-type':'text/plain'})[0]==403)
t('縮圖路徑穿越被擋',call('/api/thumbs/..%2f..%2flibrary.db')[0]==404)
print('失敗數',ok)
sys.exit(ok>0)
