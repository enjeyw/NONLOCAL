import math

def turn_to(target):
    delta = target.relative_bearing - laser.heading
    return abs((delta + math.pi) % math.tau - math.pi)

while True:
    data = get_latest_data()
    laser = data.ship.weapons.pulse_laser
    if not data.targets:
        continue

    # Choose a target, then wait for alignment.
    target = min(data.targets, key=turn_to)
    laser.set_desired_heading(target.relative_bearing)

    if target.distance < 780 and turn_to(target) < 0.02:
        result = laser.fire()
