# Usage: lo.py save IN OUT PASSWORD  |  lo.py open IN PASSWORD (prints text)
import sys, time, subprocess, uno
from com.sun.star.beans import PropertyValue
def pv(n,v):
    p=PropertyValue(); p.Name=n; p.Value=v; return p
proc=subprocess.Popen(["soffice","--headless","--norestore","--nologo","-env:UserInstallation=file:///tmp/lo-profile","--accept=socket,host=127.0.0.1,port=2002;urp;"],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
ctx=None
local=uno.getComponentContext()
resolver=local.ServiceManager.createInstanceWithContext("com.sun.star.bridge.UnoUrlResolver",local)
for _ in range(60):
    try:
        ctx=resolver.resolve("uno:socket,host=127.0.0.1,port=2002;urp;StarOffice.ComponentContext"); break
    except Exception: time.sleep(0.5)
desktop=ctx.ServiceManager.createInstanceWithContext("com.sun.star.frame.Desktop",ctx)
try:
    if sys.argv[1]=="save":
        doc=desktop.loadComponentFromURL(uno.systemPathToFileUrl(sys.argv[2]),"_blank",0,(pv("Hidden",True),))
        doc.storeToURL(uno.systemPathToFileUrl(sys.argv[3]),(pv("FilterName","writer8"),pv("Password",sys.argv[4])))
        doc.close(True); print("saved")
    else:
        args=[pv("Hidden",True)]
        if len(sys.argv)>3: args.append(pv("Password",sys.argv[3]))
        doc=desktop.loadComponentFromURL(uno.systemPathToFileUrl(sys.argv[2]),"_blank",0,tuple(args))
        if doc is None: print("NOT OPENED")
        else:
            print("TEXT:",doc.getText().getString()[:300]); doc.close(True)
finally:
    try: desktop.terminate()
    except Exception: pass
    proc.wait(timeout=30)
