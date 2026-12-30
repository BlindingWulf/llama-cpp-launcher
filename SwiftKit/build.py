import os, sys, zipfile, json, hashlib, shutil, subprocess, gzip, urllib.request, time, struct
from pathlib import Path
from model_file import ModelWriter,ModelFile,build_header
def sha(p):
 with open(p,'rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def run(*args,**kw):subprocess.run(list(map(str,args)),check=True,timeout=240,**kw)
def get(url,dest,h):
 for i in range(3):
  try:
   with urllib.request.urlopen(url,timeout=120) as r,open(dest,'wb') as f:shutil.copyfileobj(r,f)
   assert sha(dest)==h
   return
  except Exception:
   if i==2:raise
   time.sleep(3)
d=Path('Offline test with spaces')
if sys.argv[1]=='package':
 assert sha('model_file.py')=='5e65ae6c52744815827f51bfcca05fe6c309179bc7203a6002c5e0bbb65c58de'
 assert sha('new.hdr')=='5fca0fee936e60b378676462dd3b546db3ee25de70758bad7750e40f1ac6635e'
 assert sha('new.meta')=='740ca9300b529ad2c1efd70b87886a57c4ea32411de2919031a9fea00d2ff2b9'
 assert sha('stock.i8')=='e7bba652dae3f3fe5f4d369852b07f6b7d9b89eb1d758bdc339c7b46ff252dcc'
 assert gzip.open('metadata.gz').read()==Path('new.meta').read_bytes()
 out=Path('package');out.mkdir()
 for f,d in [('delta.gz','projections.gz'),('new.hdr','hybrid.hdr'),('metadata.gz','metadata.gz'),('README.txt','README.txt'),('NOTICE.txt','NOTICE.txt'),('LICENSE.txt','LICENSE.txt')]:shutil.copyfile(f,out/d)
 Path('Kit.cs').write_text('public static class Kit {public const string Delta="'+sha('delta.gz')+'",Meta="'+sha('metadata.gz')+'";}')
 csc=Path(os.environ['WINDIR'])/'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
 flags=['/nologo','/platform:x64','/optimize+','/r:System.Web.Extensions.dll','/r:System.Windows.Forms.dll','/r:System.Drawing.dll','/r:System.IO.Compression.dll','/codepage:65001']
 run(csc,*flags,'/target:winexe','/out:package/SwiftUpgrade.exe','App.cs','Engine.cs','Kit.cs')
 run(csc,*flags,'/target:exe','/r:package/SwiftUpgrade.exe','/out:Test.exe','Test.cs')
 with zipfile.ZipFile('SwiftUpgrade.zip','w',zipfile.ZIP_DEFLATED,compresslevel=6) as z:
  for f in sorted(out.iterdir()):z.write(f,f.name)
 print('ZIP',Path('SwiftUpgrade.zip').stat().st_size,sha('SwiftUpgrade.zip'),flush=True)
 assert Path('SwiftUpgrade.zip').stat().st_size<200000000
 d=Path('Offline test with spaces')
 with zipfile.ZipFile('SwiftUpgrade.zip') as z:z.extractall(d)

if sys.argv[1]=='fixture':
 p=subprocess.Popen([str((d/'SwiftUpgrade.exe').resolve())],cwd=d)
 try:
  time.sleep(3);assert p.poll() is None
  print('PASS extracted EXE stays running',flush=True)
 finally:
  if p.poll() is None:p.terminate();p.wait()
 shutil.copy('Test.exe',d)
 f=d/'test stock.basalt'
 w=ModelWriter(str(f))
 w.add_bytes('identical',bytes(range(256))*16000)
 w.add_file('dense_i8','stock.i8')
 w.add_bytes('meta',b'{"fixture":true}')
 w.close()
 m=ModelFile(str(f));assert m.verify('dense_i8')
 (d/'test.sha').write_text(sha(f))
 sections=[]
 for k,(o,n,h) in m.sections.items():
  if k=='dense_i8':h=bytes.fromhex('b1d76eb81967681fe8e5b00cab5bc2c8d076a6af24fd64f50a0f84c3bebdfcfb')
  if k=='meta':n=Path('new.meta').stat().st_size;h=bytes.fromhex(sha('new.meta'))
  sections.append((k,0,o,n,h))
 (d/'test.hdr').write_bytes(build_header(0,0,bytes(32),o+n,sections))

if sys.argv[1]=='test':
 run((d/'Test.exe').resolve(),cwd=d)
 assert [x['Alias'] for x in json.load(open(d/'profiles.json'))['Models']]==['swift-heretic','qwen4-stock']
 print('PASS separate aliases',flush=True)

if sys.argv[1]=='layout':
 # Full-size sparse fixture used only to validate the real table and changed sections.
 f=d/'Qwen4-Swift-Heretic-NVFP4.basalt'
 f.touch()
 run('fsutil','sparse','setflag',f)
 with open(f,'r+b') as g:
  g.write(Path('new.hdr').read_bytes());g.truncate(34384266927)
 m=ModelFile(str(f))
 assert m.version==2 and len(m.sections)==20
 with open(f,'r+b') as g:
  g.seek(m.section('meta')[0]);g.write(Path('new.meta').read_bytes())
  g.seek(m.section('dense_i8')[0])
  with open('stock.i8','rb') as stock,gzip.open('delta.gz') as delta:
   while True:
    x=stock.read(1024*1024)
    if not x:break
    y=delta.read(len(x))
    # Independent modulo-byte addition using carry-separated 16-bit lanes.
    a=bytearray(len(x)*2);a[::2]=x;b=bytearray(len(x)*2);b[::2]=y
    g.write((int.from_bytes(a,'little')+int.from_bytes(b,'little')).to_bytes(len(a),'little')[::2])
 assert m.verify('dense_i8') and m.verify('meta')
 assert len(json.loads(m.read('meta'))['dense_i8']['tensors'])==270
 print('PASS Basalt 0.12.0 ModelFile sparse hybrid structure and changed section checksums',flush=True)

if sys.argv[1]=='basalt':
 get('https://github.com/jesdga95/basalt/releases/download/v0.12.0/basalt-v0.12.0-windows-x64.zip','basalt.zip','80cb6ca543be672c2c8e9bbd63cfaf6680dfaf6cd9686bf8a2d43c2adaf626a8')
 with zipfile.ZipFile('basalt.zip') as z:z.extractall('engine')
 exe=next(Path('engine').rglob('basalt.exe')).resolve()
 run(sys.executable,'-m','pip','install','--only-binary=:all:','numpy==2.3.5','jinja2','regex','pyyaml','tqdm','pillow','pypdf','psutil',stdout=subprocess.DEVNULL)
 for cfg in ['checked.json','compact.json']:run(exe,'config','check',(d/cfg).resolve(),'--python',sys.executable,'--json',cwd=exe.parent.parent)
 print('PASS Basalt 0.12.0 Windows configuration checks',flush=True)

