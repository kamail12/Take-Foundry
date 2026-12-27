# Pictures from code

Order of work: scene_write, scene_look, fix what you see or what the error says, scene_render. Files go to scenes/NAME in the project folder. You may also edit them there directly.

## scene.js: Three.js, WebGL or a 2D canvas

    import * as THREE from 'three'

    export default async ({ canvas, width, height, fps, frames, seconds, params, random, footage }) => {
      const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: true })
      renderer.setSize(width, height, false)
      const scene = new THREE.Scene()
      const camera = new THREE.PerspectiveCamera(35, width / height, 0.1, 200)
      scene.add(new THREE.HemisphereLight('#ffffff', '#202020', 3))
      const box = new THREE.Mesh(new THREE.BoxGeometry(), new THREE.MeshStandardMaterial({ color: '#e5161d' }))
      scene.add(box)
      return (t, n) => {          // t in seconds, n is the frame
        box.rotation.y = t
        camera.position.set(0, 1, 6 - t * 0.5)
        camera.lookAt(0, 0, 0)
        renderer.render(scene, camera)
        return camera             // optional, records the path of the camera
      }
    }

- Draw from t alone, so every frame can be drawn on its own. For physics or particles that depend on the frame before, add `export const stepped = true`.
- Three.js VERSION is built in. Import from 'three' and from 'three/addons/…'. There is no network. Put models, textures and fonts into the scene folder and load them with a relative path.
- For a 2D canvas use canvas.getContext('2d') and return a function that draws.
- `random()` and Math.random give the same numbers every time. Change them with params.seed.
- `const clip = await footage('a3')` shows a film or picture of this project, by asset id or name. In the draw function `await clip.seek(t)`. Use clip.texture(THREE) as the map of a material, or clip.canvas with drawImage.
- An empty background stays see-through with transparent: true. That lays the scene over footage.

## index.html: titles, charts, motion graphics with HTML and CSS

The page is as large as the film. CSS animations, element.animate, requestAnimationFrame, timers and Date follow the film's clock. Relative files and 'three' work as above. `window.scene` holds width, height, seconds, params, random and footage. Set `scene.draw = (t, n) => { … }` to draw by time, and `scene.ready` to a promise to wait for.

## Any other program: C++, Rust, Python, a game engine

Write raw pictures to standard output, 8 bits per channel, rows from top to bottom, and pipe them in:

    ./my_renderer | "PROGRAM" frames --project FOLDER --name NAME --size 1920x1080 --fps 30 --pixels rgba

--pixels takes rgba, bgra or rgb. --bottom-up for OpenGL order, --transparent to keep alpha, --at 120f to place the film. Nothing is stored but the finished film. 3D programs that write numbered pictures: frames_import.

## Rough film for an AI video generator

The camera matters most: one take, no cuts, a path that flows. Plain grey shapes do for the rest. The module 'previz' has the blocks, so a scene is a list of things and a list of camera keys:

    import * as THREE from 'three'
    import { arrive, between, box, group, lamp, light, person, saloon, take, tree } from 'previz'

    // Metres. Forward is -Z, right is +X. A camera key is [frame, [right, up, back, turn, tilt, roll]], in degrees, more turn looks further left.
    const path = {
      fps: 24, fov: 45,
      ride: [[0, [0, 0]], [72, [0, 0]], [144, [0, -30]]],     // the camera rides along with the car
      keys: [[0, [3, 1.6, 6, 25, -4, 0]], [36, [4, 1.3, 1, 80, -5, 2]], [72, [3, 1, -4.5, 145, -2, 3]], [108, [0.5, 1.4, -6, 176, -4, 0]], [144, [0, 2.2, -7, 180, -9, 0]]],
    }

    export default (stage) => {
      const scene = new THREE.Scene()
      const follow = light(scene)
      scene.add(box([90, 0.1, 160], '#b0aaa7', [0, -0.07, -40]), box([9, 0.1, 160], '#6e6769', [0, -0.05, -40]))
      for (let z = 20; z > -100; z -= 12) scene.add(tree([6, 0, z]), lamp([-5.5, 0, z], 1))
      const car = saloon(), man = person({ cap: '#b56a7c' }), sign = group(box([1.2, 0.3, 0.05], '#e5161d', [0, 1.75, 0]))
      car.add(sign)
      man.position.set(1.6, 0, 0)
      scene.add(car, man)
      return take(stage, { scene, path, pose: (f, eye) => {
        car.position.z = between(path.ride, f)[1]
        arrive(sign, f, 12, 24, [0, 2, 0])     // drops in between frame 12 and 24
        follow(eye)
      } })
    }

- Shapes: box soft pole ball ring loft group. Things: person walker saloon tyre steeringWheel tree lamp. Movement: glide (camera), between (things, never overshoots), arrive. Also paint, light, bake (melts what never moves into one mesh). Add any Three.js object to them.
- Set a key every half to full second and more where the camera changes its mind. A note on a frame usually means one changed key: edit the line in scenes/NAME, call scene_render again, and the clip on the timeline is replaced.
- A flight or a chase is easier with points to look at: path.aim holds [[frame, [right, up, back]], …] in place of turn, tilt and roll, and path.lens [[frame, [roll, fov]], …]. Keep the point several metres from the camera and spread a big turn over many frames, or the picture jerks.
- In a cockpit give take the vehicle as `on` and path.mount: [[0, 1], [60, 1], [90, 0]]. At 1 the camera tilts and shakes with it, at 0 it only rides along. The ride may have a height too: [x, y, z]. path.near and path.far set how close and how far the camera sees.
- One take can change places: fill the picture with a flash, smoke or a passing wall for a few frames and swap the world behind it.
- Check the path with scene_look at a moment every second. The camera must not pass through things.
- When the camera goes behind a pillar or close past a surface, a longer film can be cut there for the generator without a visible seam.
- previz_export writes a folder with the reference clip, first and last frame, the path of the camera and a description. Keep one shot per clip and 2 to 15 seconds.
- When the generated film is there: media_import, then edit_batch with clip.swap to put it in place of the rough one. Movement, transitions, sound and notes stay.

## Addons

ADDONS
