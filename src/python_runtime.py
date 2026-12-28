"""Embedded RustPython controller. Rust supplies the budget transport functions."""
import sys
import math

send = _cic_send
receive = _cic_receive

class Frozen:
    __slots__ = ('_fields', '_path')
    def __init__(self, path, **values):
        if hasattr(self, '_fields'):
            raise AttributeError('Read-only observation')
        object.__setattr__(self, '_fields', tuple(values.items()))
        object.__setattr__(self, '_path', path)
    def __getattr__(self, name):
        if name != '_fields':
            for key, value in self._fields:
                if name == key:
                    return value
        raise AttributeError(name)
    def __setattr__(self, name, value):
        raise AttributeError('Observations are read-only; use command methods')
    def __delattr__(self, name):
        raise AttributeError('Observations are read-only')
    def __call__(self):
        result = get_latest_data()
        for key in self._path:
            result = result[key] if type(key) is int else getattr(result, key)
        return result

class Target(Frozen):
    def __call__(self):
        return next((t for t in get_latest_data().targets if t.id == self.id), None)

class Targets(tuple):
    def __call__(self):
        return get_latest_data().targets

class Bays(tuple):
    def __call__(self):
        return get_latest_data().ship.weapons.bays

class Reactor(Frozen):
    pass

current_line = 1
cached = None

def resume():
    global request, budget, packet
    request = receive()
    budget = request['budget']
    packet = {'commands': [], 'lines': []}

def flush():
    packet['used'] = request['budget'] - budget
    send(packet)

def exchange():
    flush()
    resume()

def charge(cost, line=None):
    global budget
    while cost:
        if budget == 0:
            exchange()
        used = min(cost, budget)
        budget -= used
        cost -= used
    if line is not None:
        packet['lines'].append((request['budget'] - budget - 1, line))

def now_us():
    return request['now_us'] + (request['budget'] - budget) * request['cycle_us']

class Clock:
    def time(self):
        return now_us() / 1000000
    def cycles(self):
        return request['cycles'] + request['budget'] - budget

def sleep_until(seconds):
    if type(seconds) not in (int, float) or not math.isfinite(seconds) or seconds > 1e12:
        raise ValueError('Expected a finite deadline in seconds up to 1e12')
    if seconds > clock.time():
        packet['wake_us'] = round(seconds * 1000000)
        exchange()

def sleep(seconds):
    if type(seconds) not in (int, float) or seconds < 0:
        raise ValueError('Expected non-negative seconds')
    sleep_until(clock.time() + seconds)

clock = Clock()

def command(kind, value=None, cost=4):
    charge(cost)
    event = {'kind': kind}
    if value is not None:
        event['value'] = value
    packet['commands'].append(event)
    exchange()

def get_latest_data():
    charge(2)
    exchange()
    return observation()

def observation():
    global cached
    s = request['snapshot']
    packet['observation_us'] = s['sample_us']
    timestamp = s['sample_us'] / 1000000
    if cached is not None and cached.time == timestamp:
        return cached
    values = s['weapons'] or [dict(heading=s['heading'], shot_cost=5)]
    bays = Bays(Laser(('ship','weapons','bays',i), bay=i, timestamp=timestamp, **v)
                for i,v in enumerate(values))
    weapons = {'pulse_laser': bays[0], 'bays': bays, 'timestamp': timestamp}
    for i, bay in enumerate(bays):
        weapons['bay_' + str(i+1)] = bay
    ship = Frozen(('ship',), timestamp=timestamp, hull=s['hull'],
        reactor=Reactor(('ship','reactor'), power=s['power'], timestamp=timestamp),
        weapons=Frozen(('ship','weapons'), **weapons),
        capacitor=Capacitor(('ship','capacitor'), timestamp=timestamp, energy=s['energy'], capacity=s['capacity']))
    targets = Targets(Target((), timestamp=timestamp, **t) for t in s['targets'])
    cached = Frozen((), time=timestamp, timestamp=timestamp, ship=ship, targets=targets)
    return cached

def marker_id(id):
    if not isinstance(id, str):
        raise TypeError('Marker ID must be a string')

def marker_number(value, name):
    if type(value) not in (int, float) or not math.isfinite(value) or abs(value) > 3.4028235e38:
        raise ValueError(name + ' must be a finite number')

def lay_point_marker(id, heading, dist):
    marker_id(id)
    marker_number(heading, 'Heading')
    marker_number(dist, 'Distance')
    if dist < 0:
        raise ValueError('Distance must be non-negative')
    command('PointMarker', {'id': id, 'heading': float(heading), 'dist': float(dist)})

def lay_angle_marker(id, heading):
    marker_id(id)
    marker_number(heading, 'Heading')
    command('AngleMarker', {'id': id, 'heading': float(heading)})

def clear_marker(id):
    marker_id(id)
    command('ClearMarker', id)

def clear_all_markers():
    command('ClearAllMarkers')

class FireResult(tuple):
    __slots__ = ()
    @property
    def success(self):
        return self[0]
    @property
    def reason(self):
        return self[1]
    @property
    def timestamp(self):
        return self[2]
    def __bool__(self):
        return self.success

class Laser(Frozen):
    def set_desired_heading(self, angle):
        if not isinstance(angle, (int, float)) or not math.isfinite(angle) or abs(angle) > 3.4028235e38:
            raise ValueError('Heading must be a finite number')
        if self.bay == 0:
            command('Aim', float(angle), 24)
        else:
            command('AimBay', {'bay': self.bay, 'angle': float(angle)}, 24)
    def fire(self):
        command('FireBay', self.bay)
        result = request['fire_result']
        reason = result['reason']
        return FireResult((reason is None, reason, result['timestamp']))

class Capacitor(Frozen):
    pass

def observation_name(value):
    if type(value) is Frozen:
        path = object.__getattribute__(value, '_path')
        if path == ('ship',):
            return 'Ship'
        if path == ('ship', 'weapons'):
            return 'Weapons'
        return 'Observation'
    return type(value).__name__

def preview(value, depth=0):
    # Never call player-defined repr methods, properties, or iterators.
    kind = type(value)
    if kind in (bool, float, type(None)):
        return repr(value)
    if kind is int:
        return repr(value) if value.bit_length() < 512 else '<large int>'
    if kind is str:
        return repr(value[:120]) + ('…' if len(value) > 120 else '')
    if depth >= 2:
        return '<' + observation_name(value) + '>'
    if kind is FireResult:
        return f'FireResult(success={value.success}, reason={value.reason!r}, timestamp={value.timestamp})'
    if kind in (list, tuple, Targets, Bays):
        return '[' + ', '.join(preview(v, depth + 1) for v in value[:4]) + (', …' if len(value) > 4 else '') + ']'
    if kind is dict:
        items = []
        for k, v in value.items():
            if len(items) == 4:
                items.append('…')
                break
            items.append(preview(k, depth + 1) + ': ' + preview(v, depth + 1))
        return '{' + ', '.join(items) + '}'
    if kind in (Frozen, Target, Laser, Capacitor, Reactor):
        return observation_name(value) + preview(dict(object.__getattribute__(value, '_fields')), depth + 1)
    return '<' + observation_name(value) + '>'

seen_values = {}

def capture_values(frame):
    scope_name = frame.f_code.co_name
    scope_key = str(frame.f_code.co_firstlineno) + ':' + scope_name
    for index, (name, value) in enumerate(frame.f_locals.items()):
        if index >= 64:
            break
        if name.startswith('__') or name in ('ship', 'targets', 'math', 'clock', 'sleep', 'sleep_until', 'get_latest_data') or name in DEBUG_NAMES:
            continue
        key = scope_key + ':' + name
        if key not in seen_values and len(seen_values) >= 256:
            continue
        display = preview(value)[:400]
        kind = observation_name(value)
        if seen_values.get(key) != (kind, display):
            seen_values[key] = (kind, display)
            packet.setdefault('values', []).append((request['budget'] - budget, key, {
                'name': name, 'scope': scope_name, 'kind': kind, 'display': display,
            }))

def trace(frame, event, arg):
    global current_line
    if frame.f_code.co_filename == 'controller.py':
        frame.f_trace_opcodes = True
        if event in ('opcode', 'return', 'exception'):
            capture_values(frame)
        if event == 'opcode':
            current_line = frame.f_lineno
            charge(1, current_line)
    return trace

# This is a restricted local scripting environment, not a hostile-code sandbox.
import builtins

def controller_import(name, globals=None, locals=None, fromlist=(), level=0):
    if level != 0 or name != 'math':
        raise ImportError('Only the math module is available to controllers')
    return math

allowed = {name: getattr(builtins, name) for name in (
    'abs', 'all', 'any', 'bool', 'dict', 'enumerate', 'filter', 'float',
    'int', 'len', 'list', 'map', 'max', 'min', 'range', 'reversed', 'round',
    'set', 'sorted', 'str', 'sum', 'tuple', 'zip', 'Exception', 'ValueError')}
allowed['__import__'] = controller_import
initial = receive()
try:
    code = compile(initial['source'], 'controller.py', 'exec')
except SyntaxError as error:
    send({'error': f'Line {error.lineno}: {error.msg}'})
    raise SystemExit
send({'ready': True})
DEBUG_NAMES = ('lay_point_marker','lay_angle_marker','clear_marker','clear_all_markers')
while True:
    resume()
    seen_values = {}
    data = observation()
    scope = {'__builtins__': allowed, 'ship': data.ship, 'targets': data.targets, 'math': math,
             'clock': clock, 'sleep': sleep, 'sleep_until': sleep_until, 'get_latest_data': get_latest_data,
             'lay_point_marker': lay_point_marker, 'lay_angle_marker': lay_angle_marker,
             'clear_marker': clear_marker, 'clear_all_markers': clear_all_markers}
    try:
        sys.settrace(trace)
        exec(code, scope, scope)
        sys.settrace(None)
        packet['done'] = True
    except Exception as error:
        sys.settrace(None)
        packet['error'] = f'Line {current_line}: {type(error).__name__}: {error}'
    flush()
