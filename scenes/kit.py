"""Small modelling kit: every part of the scene is its own named object."""
import bpy,math,random
import numpy as np
from mathutils import Vector as V,Matrix
R=random.Random(4)
def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)
def coll(name):
    c=bpy.data.collections.get(name)
    if not c:c=bpy.data.collections.new(name);bpy.context.scene.collection.children.link(c)
    return c
class Mesh:
    def __init__(s):s.v=[];s.f=[];s.m=[];s.mats=[]
    def mat(s,m):
        if m not in s.mats:s.mats.append(m)
        return s.mats.index(m)
    def add(s,vs,fs,m):
        o=len(s.v);s.v+=[tuple(p) for p in vs];k=s.mat(m)
        for f in fs:s.f.append(tuple(i+o for i in f));s.m.append(k)
    def box(s,c,size,m,rot=None):
        x,y,z=[a/2 for a in size];r=rot or Matrix.Identity(3);c=V(c)
        s.add([c+r@V((a*x,b*y,d*z)) for a in(-1,1) for b in(-1,1) for d in(-1,1)],[(0,1,3,2),(4,6,7,5),(0,4,5,1),(2,3,7,6),(0,2,6,4),(1,5,7,3)],m)
    def beam(s,p,q,w,h,m,up=(0,0,1)):
        p,q=V(p),V(q);d=(q-p);L=d.length
        if L<1e-5:return
        d/=L;u=V(up)
        if abs(d.dot(u))>.98:u=V((1,0,0))
        a=d.cross(u).normalized();b=a.cross(d).normalized();r=Matrix((d,a,b)).transposed();s.box((p+q)/2,(L,w,h),m,r)
    def tube(s,p,q,r0,r1,m,n=10,cap=True):
        p,q=V(p),V(q);d=(q-p).normalized();u=V((0,0,1)) if abs(d.z)<.95 else V((1,0,0));a=d.cross(u).normalized();b=d.cross(a)
        vs=[]
        for c,r in((p,r0),(q,r1)):vs+=[c+(a*math.cos(i*2*math.pi/n)+b*math.sin(i*2*math.pi/n))*r for i in range(n)]
        fs=[(i,(i+1)%n,n+(i+1)%n,n+i) for i in range(n)]
        if cap:fs+=[tuple(range(n))[::-1],tuple(range(n,2*n))]
        s.add(vs,fs,m)
    def ball(s,c,r,m,n=10,sq=(1,1,1)):
        vs=[];fs=[];k=n//2;c=V(c)
        for i in range(k+1):
            t=math.pi*i/k
            for j in range(n):p=2*math.pi*j/n;vs.append(c+V((r*sq[0]*math.sin(t)*math.cos(p),r*sq[1]*math.sin(t)*math.sin(p),r*sq[2]*math.cos(t))))
        for i in range(k):
            for j in range(n):fs.append((i*n+j,(i+1)*n+j,(i+1)*n+(j+1)%n,i*n+(j+1)%n))
        s.add(vs,fs,m)
    def obj(s,name,c,smooth=False,at=None):
        me=bpy.data.meshes.new(name);me.from_pydata(s.v,[],s.f)
        for m in s.mats:me.materials.append(m)
        me.polygons.foreach_set('material_index',s.m)
        if smooth:me.polygons.foreach_set('use_smooth',[True]*len(s.f))
        me.update();o=bpy.data.objects.new(name,me);coll(c).objects.link(o)
        if at:o.matrix_world=at
        return o
def bevel(names,w=.018):
    # worn, rounded edges that catch the light
    for o in bpy.data.objects:
        if o.type=='MESH' and any(o.name.startswith(n) for n in names):
            b=o.modifiers.new('Worn edges','BEVEL');b.width=w;b.segments=2;b.limit_method='ANGLE';b.angle_limit=.9;b.harden_normals=True
def inst(o,name,c,m):
    n=bpy.data.objects.new(name,o.data);coll(c).objects.link(n);n.matrix_world=m;return n
def frame(p,ang,s=1.0):return Matrix.Translation(V(p))@Matrix.Rotation(ang,4,'Z')@Matrix.Scale(s,4)
_c={}
def paint(name,col,rough=.6,metal=0.,dirt=None,dirt_amt=.4,scale=2.,bump=0.,streak=1.,vary=.0,emit=None,power=0.,thin=0.):
    """one flexible paint: base colour, worn patches, streaks running down, per-object variation"""
    if name in _c:return _c[name]
    m=bpy.data.materials.new(name);m.use_nodes=True;n=m.node_tree.nodes;l=m.node_tree.links;b=n['Principled BSDF']
    b.inputs['Roughness'].default_value=rough;b.inputs['Metallic'].default_value=metal;b.inputs['Base Color'].default_value=(*col,1);src=None
    if dirt or bump or vary:
        tc=n.new('ShaderNodeTexCoord');mp=n.new('ShaderNodeMapping');mp.inputs['Scale'].default_value=(1,1,1/streak);l.new(tc.outputs['Object'],mp.inputs[0])
        nz=n.new('ShaderNodeTexNoise');nz.inputs['Scale'].default_value=scale;nz.inputs['Detail'].default_value=9;nz.inputs['Roughness'].default_value=.68;l.new(mp.outputs[0],nz.inputs['Vector'])
        mx=n.new('ShaderNodeMix');mx.data_type='RGBA';mx.inputs[6].default_value=(*col,1);mx.inputs[7].default_value=(*(dirt or col),1)
        rp=n.new('ShaderNodeValToRGB');rp.color_ramp.elements[0].position=.42;rp.color_ramp.elements[1].position=.60;rp.color_ramp.elements[1].color=(dirt_amt,)*3+(1,);l.new(nz.outputs[0],rp.inputs[0]);l.new(rp.outputs[0],mx.inputs[0]);src=mx.outputs[2]
        if vary:
            oi=n.new('ShaderNodeObjectInfo');hs=n.new('ShaderNodeHueSaturation');mr=n.new('ShaderNodeMapRange');mr.inputs[3].default_value=1-vary;mr.inputs[4].default_value=1+vary;l.new(oi.outputs['Random'],mr.inputs[0]);l.new(mr.outputs[0],hs.inputs['Value']);l.new(src,hs.inputs['Color']);src=hs.outputs[0]
        l.new(src,b.inputs['Base Color'])
        if bump:
            bp=n.new('ShaderNodeBump');bp.inputs['Strength'].default_value=bump;bp.inputs['Distance'].default_value=.02;l.new(nz.outputs[0],bp.inputs['Height']);l.new(bp.outputs[0],b.inputs['Normal'])
    if emit:b.inputs['Emission Color'].default_value=(*emit,1);b.inputs['Emission Strength'].default_value=power
    if thin:
        t=n.new('ShaderNodeBsdfTranslucent');t.inputs[0].default_value=(col[0]*1.5,col[1]*1.6,col[2]*.6,1);a=n.new('ShaderNodeMixShader');a.inputs[0].default_value=thin;l.new(b.outputs[0],a.inputs[1]);l.new(t.outputs[0],a.inputs[2]);l.new(a.outputs[0],n['Material Output'].inputs[0])
    _c[name]=m;return m
