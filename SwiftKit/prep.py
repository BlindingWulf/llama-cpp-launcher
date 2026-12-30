"""Build-only. Read exactly two projection sections, metadata and tables. Do not fetch a full checkpoint."""
import urllib.request as http, hashlib, pathlib, concurrent.futures, time, json, gzip, os, shutil, sys
from pathlib import Path
def sha(d): return hashlib.sha256(d).hexdigest()
def read(url,s,n):
 for attempt in range(5):
  try:
   with http.urlopen(http.Request(url,headers={'Range':'bytes=%d-%d'%(s,s+n-1),'User-Agent':'SwiftKit-build/1.0'}),timeout=90) as r:
    assert r.status==206 and r.headers['Content-Range'].startswith('bytes %d-%d/'%(s,s+n-1)), 'Server ignored range'
    d=r.read(n)
    assert len(d)==n
    return d
  except Exception as e:
   print('Retry',s,n,type(e).__name__,str(e)[:80],flush=True)
   if attempt==4:raise
   time.sleep(3*(attempt+1))
urls=['https://huggingface.co/jesdga/Qwen4-35B-A3B-Basalt/resolve/e986e975935d96b01f491dd9f9bf4ca9dce112d5/Qwen4-35B-A3B-NVFP4.basalt','https://huggingface.co/geoffsym/OS-Software_Swift-Qwen4-35B-A3B-Uncensored-Heretic-basalt/resolve/97f95576a5d88fd47aa732d5b68e07d74d467534/OS-Software_Swift-Qwen4-35B-A3B-Uncensored-Heretic-NVFP4.basalt']
def getutil():
 d=http.urlopen('https://raw.githubusercontent.com/jesdga95/basalt/v0.12.0/tools/model_file.py').read()
 assert sha(d)=='5e65ae6c52744815827f51bfcca05fe6c309179bc7203a6002c5e0bbb65c58de'
 Path('model_file.py').write_bytes(d)
getutil()
from model_file import HEADER,ENTRY,build_header
def table(i):
 h=Path(str(i)+'.hdr').read_bytes()
 return {n.rstrip(b'\0').decode():(o,s,d.hex()) for n,o,s,d,p,r in (ENTRY.unpack_from(h,64+128*j) for j in range(HEADER.unpack_from(h)[2]))}
for i,url in enumerate(urls):
 data=read(url,0,65536)
 assert sha(data)==['648aacc446137f0c2ecb1319d69903048387f65cade09a0895d37f4b50cea92d','71aa66098380e662c76e6462cfeb0c57876d9c794fc31671cb8a0e474c90e65c'][i]
 Path(str(i)+'.hdr').write_bytes(data)
 o,n,h=table(i)['meta']
 meta=read(url,o,n)
 assert sha(meta)==h
 Path(str(i)+'.meta').write_bytes(meta)
 print('Verified table and metadata',i,flush=True)
assert json.load(open('0.meta',encoding='utf8'))['dense_i8']==json.load(open('1.meta',encoding='utf8'))['dense_i8']
a=table(0);t=table(1)
name='Swift Heretic Qwen4-35B-A3B NVFP4 Hybrid'
d=open('0.meta','rb').read().replace(b'"name":"Qwen4-35B-A3B"',b'"name":"'+name.encode()+b'"',1)
extra={'hybrid':{'source':'jesdga/Qwen4-35B-A3B-Basalt@e986e975935d96b01f491dd9f9bf4ca9dce112d5','dense_i8':'geoffsym/OS-Software_Swift-Qwen4-35B-A3B-Uncensored-Heretic-basalt@97f95576a5d88fd47aa732d5b68e07d74d467534','changes':'All dense_i8 projections taken directly from target. Other section payloads except this metadata are from stock. Original source shard list refers to stock.'}}
d=d.rstrip()[:-1]+b','+json.dumps(extra).encode()[1:]
assert json.loads(d)['name']==name
open('new.meta','wb').write(d)
a['meta']=(a['meta'][0],len(d),hashlib.sha256(d).hexdigest());a['dense_i8']=(*a['dense_i8'][:2],t['dense_i8'][2])
h=build_header(0,0,bytes(32),sum(a['meta'][:2]),[(n,0,o,l,bytes.fromhex(d)) for n,(o,l,d) in a.items()])
open('new.hdr','wb').write(h)
print(len(d),sum(a['meta'][:2]),hashlib.sha256(h).hexdigest())
assert sha(h)=='5fca0fee936e60b378676462dd3b546db3ee25de70758bad7750e40f1ac6635e'
cs=32*1024**2
def project(j):
 for i,url in enumerate(urls):
  o,n,_=table(i)['dense_i8']
  assert n==1420887040
  file=Path(f'{i}.part{j}')
  if not file.exists():file.write_bytes(read(url,o+j*cs,min(cs,n-j*cs)))
 print('Both projections chunk',j,flush=True)
with concurrent.futures.ThreadPoolExecutor(6) as pool:list(pool.map(project,range(43)))
import numpy as np
hs=[hashlib.sha256(),hashlib.sha256()]
with gzip.GzipFile('delta.gz','wb',compresslevel=5,mtime=0) as z, open('stock.i8','wb') as stock:
 for j in range(43):
  x,y=[Path(f'{i}.part{j}').read_bytes() for i in [0,1]]
  stock.write(x)
  hs[0].update(x);hs[1].update(y)
  z.write((np.frombuffer(y,np.uint8)-np.frombuffer(x,np.uint8)).tobytes())
for i,hash_ in enumerate(hs):
 print('dense_i8',i,hash_.hexdigest(),flush=True)
 assert hash_.hexdigest()==table(i)['dense_i8'][2]
with gzip.GzipFile('metadata.gz','wb',compresslevel=6,mtime=0) as z:z.write(Path('new.meta').read_bytes())
