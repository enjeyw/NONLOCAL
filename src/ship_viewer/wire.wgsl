const ONLINE_GREEN = vec3f(0.13,0.82,0.47);

struct Settings {
    rotation: vec4f,
    center_scale: vec4f,
    pan_size: vec4f,
    width_structure_system_hidden: vec4f,
    fade_focus_hover_perspective: vec4f,
    pivot_angle: vec4f,
    origin_dpi: vec4f,
    tint: vec4f,
    joints: array<mat4x4f, 4>,
    coils: vec4f,
    pulse: vec4f, // aperture, discharge, leading edge, trailing edge
    telemetry: vec4f, // turret linear RGB, capacitor charge in cells per bank
}
@group(0) @binding(0) var<uniform> u: Settings;
@group(0) @binding(1) var surface: texture_depth_2d;

// Project to logical points. z/w remains affine across each projected triangle.
fn project(p:vec4f)->vec3f {
    var v=p.xyz;
    if p.w < -1.0 {
        v=(u.joints[u32(-p.w-2.0)]*vec4f(v,1.0)).xyz;
    } else if p.w==5.0 {
        let a=u.pivot_angle.w;
        let q=v-u.pivot_angle.xyz;
        v=u.pivot_angle.xyz+vec3f(cos(a)*q.x-sin(a)*q.y,sin(a)*q.x+cos(a)*q.y,q.z);
    }
    v-=u.center_scale.xyz;
    let r=u.rotation;
    v+=2.0*cross(r.xyz,cross(r.xyz,v)+r.w*v);
    let k=1.0/(1.0-u.fade_focus_hover_perspective.w*v.z);
    return vec3f(u.pan_size.xy+v.xy*vec2f(1,-1)*u.center_scale.w*k,v.z*k);
}
fn clip(p:vec3f)->vec4f {
    return vec4f(p.xy*vec2f(2,-2)/u.pan_size.zw,0.5-p.z/64.0,1);
}
@vertex fn solid(@location(0) p:vec4f)->@builtin(position) vec4f {
    return clip(project(p));
}
@fragment fn selected_face(@builtin(position) pos:vec4f)->@location(0) vec4f {
    let pixel=vec2i(pos.xy-u.origin_dpi.xy);
    if pos.z>textureLoad(surface,pixel,0)+0.000001 {discard;}
    return vec4f(0.0035,0.0175,0.027,1.);
}
struct Line {
    @builtin(position) pos: vec4f,
    @location(0) dist_width: vec2f,
    @location(1) color: vec4f,
}
@vertex fn edge(@location(0) a:vec4f,@location(1) b:vec4f,@location(2) style:vec4f,@builtin(vertex_index) i:u32)->Line{
    if style.z>0. {
        let corner=vec2f(f32(i&1u),f32(i>>1u))*2.-1.;
        return Line(vec4f(corner,0.,1.),vec2f(0.,-1.),vec4f(0.));
    }
    let control=u.fade_focus_hover_perspective;
    let show_cannon=control.y<0. || control.y==7.;
    let fx=style.z<0.;
    let internal=style.z<=-3.;
    var p=project(a);
    var q=project(b);
    var light=0.;
    if fx {
        if internal {
            // The first ring energises the full chamber. Each later ring extends the taper.
            if style.w==4. { light=u.pulse.x; }
            else { light=u.coils[u32(style.w)]; }
            light=(0.46*light+0.54*u.pulse.y)*(1.-u.pulse.w);
        }
        if !show_cannon || select(u.pulse.y,light,internal)<=0. {
            return Line(vec4f(2.,2.,0.,1.),vec2f(0.),vec4f(0.));
        }
        let muzzle=vec3f(4.8,0.,0.);
        // Stop short of the perspective eye even for an end-on orbit.
        if style.z == -1. {
            p=project(vec4f(muzzle+vec3f(5.*u.pulse.w,0.,0.),-1.));
            q=project(vec4f(muzzle+vec3f(5.*u.pulse.z,0.,0.),-1.));
        } else if style.z == -2. {
            let center=muzzle+vec3f(0.58*u.pulse.z,0.,0.);
            let r=0.17+0.52*u.pulse.z;
            p=project(vec4f(center+a.xyz*r,-1.));
            q=project(vec4f(center+b.xyz*r,-1.));
        }
    } else if show_cannon && style.y==7. && style.w>0. {
        // The whole chamber energises together. Keep its retaining hoops
        // dimmer than the four sequential focusing rings.
        if style.w==6. { light=0.60*u.coils.x; }
        else if style.w==5. { light=u.pulse.x; }
        else { light=u.coils[u32(style.w)-1u]; }
    }
    let delta=q.xy-p.xy;
    let normal=vec2f(-delta.y,delta.x)/max(length(delta),0.00001);
    let weight=u.width_structure_system_hidden;
    let bridge=u.tint.w==2.;
    let selected=style.y==control.y || style.y==control.z;
    let cell=bridge && style.y==1. && style.w>0.;
    let fill=clamp(u.telemetry.w-(style.w-1.),0.,1.);
    var radius=weight.x*style.x*0.5*(1.+light*0.85);
    // Match the study's one-pixel WebGL strokes even on Retina displays.
    // Subpixel details keep their lighter weights. Bloom comes from the HDR pass.
    if cell {radius*=1.+0.35*fill;}
    if bridge {radius=min(radius,0.5/u.origin_dpi.z);}
    if u.tint.w==3. {radius=min(radius,0.74/u.origin_dpi.z);}
    if fx {
        let scale=clamp(u.center_scale.w,70.,350.);
        radius=select(0.65,scale*0.014*style.w*style.w,style.z == -1.);
        if style.z == -3. {
            let zoom=1.+control.w*select(p.z,q.z,i>=2u);
            radius=select(a.w,b.w,i>=2u)*u.center_scale.w*zoom*1.55;
        }
        if style.z == -4. { radius=0.38+0.48*light; }
    }
    // Give bright title strokes room for a soft shoulder outside the hairline.
    let padding=select(1.85,11.,u.tint.w==3. && style.x>0.65);
    let d=select(-1.0,1.0,(i&1u)==1u)*(radius+padding/u.origin_dpi.z);
    let position=select(p,q,i>=2u)+vec3f(normal*d,0);
    if fx {
        var emission=vec4f(0.23,1.25,2.,u.pulse.y*0.65);
        if style.z == -1. {
            if style.w==1. { emission=vec4f(3.,4.,4.,u.pulse.y); }
            else { emission=vec4f(0.06,1.,2.,u.pulse.y*0.52/(style.w-1.)); }
        }
        // Negative alpha distinguishes the field inside the hull in X-ray mode.
        if internal {
            let focus=smoothstep(2.755,4.80,select(a.x,b.x,i>=2u));
            let energy=mix(vec3f(0.035,0.95,2.),vec3f(1.6,2.7,3.),focus*focus);
            emission=vec4f(energy,-light*mix(0.44,0.96,focus));
        }
        let halo=(style.z == -1. && style.w>1.) || style.z == -3.;
        return Line(clip(position),vec2f(d,select(radius,-radius,halo)),emission);
    }
    let id=style.y;
    let hull=id==3.0;
    var alpha=select(weight.z,weight.y,hull);
    var color=select(u.tint.rgb,vec3f(0.65,0.73,0.78),hull);
    if a.w<0.0 {
        // Subpixel hardware crowds the bridge. Preserve long silhouette strokes.
        let near=smoothstep(45.,160.,u.center_scale.w);
        let fine=smoothstep(0.35,0.95,style.x);
        alpha*=mix(0.26+0.43*fine,1.,near);
        let small=smoothstep(45.,94.,u.center_scale.w);
        alpha*=mix(0.36+0.54*smoothstep(10.,38.,length(delta)),1.,small);
        // Keep sub-panel grids below the brightness of their frame.
        if id==4. || id==11. {
            alpha*=mix(0.23,0.83,smoothstep(0.24,0.8,style.x));
        }
        if u.tint.w==1. {color=u.tint.rgb;}
    }
    if control.y>=0.0 {alpha=0.023;}
    if selected {
        alpha=1.0;
        color=select(vec3f(1),vec3f(1,0.048,0.02),u.tint.w==1.);
        if bridge {color=vec3f(0.17,0.88,1.); alpha=0.84;}
    }
    // Keep telemetry visible when a system is selected or isolated.
    if cell {
        color=mix(vec3f(0.24,0.34,0.39),ONLINE_GREEN,fill);
        alpha=mix(0.38,1.,fill);
    }
    // Only the ventral housing and barrels move. Keep the fixed socket neutral.
    if id==9. && u.tint.w==2. && a.w < -1. {
        color=u.telemetry.rgb;
        alpha=1.;
    }
    if light>0. {
        let energy=mix(vec3f(0.03,1.35,2.1),vec3f(2.4,3.,3.2),smoothstep(0.75,1.,light));
        color=mix(color,energy,smoothstep(0.,0.6,light));
        alpha=mix(alpha,1.,smoothstep(0.,0.6,light));
    }
    // Segment number comes from the fixed quadrant in ship coordinates.
    if !bridge && id==15.0 && (control.y<0.0 || selected) {
        let segment=select(select(2.,3.,a.y>0.),select(1.,0.,a.y>0.),a.z>0.);
        let charge=clamp(u.origin_dpi.w-segment,0.,1.);
        color=mix(u.tint.rgb,ONLINE_GREEN,charge);
        alpha=mix(alpha*0.8,1.,charge);
    }
    if bridge && !selected {
        // Only the outer arcs carry current. Leave their inboard trusses neutral.
        let arc=id==15. && min(length(a.yz),length(b.yz))>1.05;
        let stage=(id==7. || id==16.) && style.w>0.;
        if arc || stage || id==5. {
            let quadrant=select(select(2.,3.,a.y>0.),select(1.,0.,a.y>0.),a.z>0.);
            let online=arc && u.origin_dpi.w>=quadrant+1.;
            color=select(vec3f(0.48,0.085,0.066),ONLINE_GREEN,online);
            alpha=select(0.54,1.,online);
        }
        let inspecting=control.z>=0.;
        let live_part=cell || (id==9. && a.w < -1.) || arc || stage || id==5.;
        let structure=select(0.55,0.24,inspecting);
        alpha*=select(structure,select(1.,0.14,inspecting),live_part);
    }
    if u.tint.w==3. {
        // The focal plane and the direction of the key light stay fixed as the ship moves.
        let near=1.-smoothstep(0.25,1.75,abs(position.z));
        let key=smoothstep(-0.65,0.45,dot(position.xy/u.pan_size.zw,vec2f(0.7,-1.1)));
        let strength=mix(0.26,1.,near)*mix(0.38,1.35,key);
        let accent=(id==7. || id==16.) && style.w>0.;
        color=u.tint.rgb;
        if id==15. && min(length(a.yz),length(b.yz))>1.05 {
            let quadrant=select(select(2.,3.,a.y>0.),select(1.,0.,a.y>0.),a.z>0.);
            if u.origin_dpi.w>=quadrant+1. {color=ONLINE_GREEN;}
        }
        if id==1. && style.w>0. {color=mix(color,ONLINE_GREEN,fill);}
        if id==9. && a.w < -1. {color=u.telemetry.rgb;}
        let bright=smoothstep(0.69,0.97,style.x);
        color*=strength*mix(0.84,3.6,bright);
        alpha=mix(0.14,0.78,smoothstep(0.25,0.93,style.x));
        if accent {alpha=max(alpha,0.63);}
    }
    return Line(clip(position),vec2f(d,radius),vec4f(color,alpha));
}
@fragment fn ink(line:Line)->@location(0) vec4f{
    let pixel=vec2i(line.pos.xy-u.origin_dpi.xy);
    let z=textureLoad(surface,pixel,0);
    if line.dist_width.y<0. && line.color.a==0. {
        if z>=1. || u.width_structure_system_hidden.w==1. || u.fade_focus_hover_perspective.y>=0. {discard;}
        // Give the front surface a dark, continuous fill. Only the exposed
        // lines above it should contribute appreciably to the bridge glow.
        if u.tint.w==2. {return vec4f(0.003,0.006,0.009,1.);}
        // A depth discontinuity gives a contour even on curved faces.
        let dx=vec2i(1,0);
        let dy=vec2i(0,1);
        let xz=vec2f(textureLoad(surface,pixel-dx,0),textureLoad(surface,pixel+dx,0));
        let yz=vec2f(textureLoad(surface,pixel-dy,0),textureLoad(surface,pixel+dy,0));
        let grad=64.*u.center_scale.w*u.origin_dpi.z;
        let rim=smoothstep(2.,9.,(max(max(xz.x,xz.y),max(yz.x,yz.y))-z)*grad);
        let slope=clamp(vec2f(xz.y-xz.x,yz.y-yz.x)*grad*0.5,vec2f(-3.),vec2f(3.));
        let light=dot(normalize(vec3f(slope,1.)),vec3f(-0.36,-0.8,0.46));
        if u.tint.w==3. {
            // Grazing light traces curved shells. Dither the dark faces in screen space.
            let grain=fract(52.982*fract(dot(line.pos.xy,vec2f(0.06711,0.00584))));
            let key=pow(max(light,0.),6.);
            let focus=1.-smoothstep(0.25,1.7,abs(z-0.5)*64.);
            // Suppress planar slopes. Only a break in the depth gradient catches the rim.
            let curvature=max(abs(xz.x+xz.y-2.*z),abs(yz.x+yz.y-2.*z))*grad;
            let contour=rim*smoothstep(2.,10.,curvature);
            let wash=0.001+grain*0.002+focus*(0.009*key+contour*(0.06+0.40*key));
            return vec4f(u.tint.rgb*wash,1.);
        }
        let fade=clamp(1.-u.fade_focus_hover_perspective.x*(0.5+(z-0.5)*6.),0.1,1.);
        return vec4f(u.tint.rgb,(0.009+0.022*max(light,0.)+mix(0.07,0.17,smoothstep(45.,94.,u.center_scale.w))*rim)*fade*u.width_structure_system_hidden.z);
    }
    let pixel_size=1./(u.center_scale.w*u.origin_dpi.z);
    let bias=select(0.008+1.1*pixel_size,0.001+0.95*pixel_size,u.tint.w>=2.)/64.;
    var hidden=u.width_structure_system_hidden.w;
    if u.tint.w==3. {
        // Keep the first few layers legible, then fade distant structure into the background.
        let behind=max(0.,line.pos.z-z-bias)*64.;
        hidden*=mix(1.,0.28,smoothstep(0.1,1.6,behind));
    }
    if u.tint.w==2. && u.fade_focus_hover_perspective.z>=0. {hidden=0.047;}
    if line.color.a<0. && hidden>0. {hidden=max(hidden,0.65);}
    let visibility=select(1.,hidden,line.pos.z>z+bias);
    let opacity=abs(line.color.a)*visibility;
    let depth=clamp(1.-u.fade_focus_hover_perspective.x*(0.5+(line.pos.z-0.5)*6.),0.1,1.);
    let d=abs(line.dist_width.x)*u.origin_dpi.z;
    let r=line.dist_width.y*u.origin_dpi.z;
    if r<0. {
        let x=d/r;
        return vec4f(line.color.rgb,exp(-5.*x*x)*opacity*depth);
    }
    let coverage=clamp(r+0.5-d,0.,min(2.*r,1.));
    if u.tint.w==3. {
        let glow=smoothstep(0.55,0.75,abs(line.color.a));
        let halo=r*(0.15*exp(-0.7*d*d)+0.16*glow*exp(-0.045*d*d));
        let tint=select(line.color.rgb,line.color.rgb*vec3f(0.78,0.91,1.),line.pos.z>z+bias);
        return vec4f(tint,min(1.,coverage+halo)*opacity*depth);
    }
    let fringe=select(0.095*min(r,1.)*exp(-1.5*d*d),0.,u.tint.w==2.);
    return vec4f(line.color.rgb,(coverage+fringe)*opacity*depth);
}
