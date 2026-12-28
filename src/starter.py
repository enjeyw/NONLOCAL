while True:
    data = get_latest_data()
    laser = data.ship.weapons.pulse_laser

    if data.targets:
        target = data.targets[0]
        laser.set_desired_heading(target.relative_bearing)
        if target.distance < 780 and data.ship.capacitor.energy >= laser.shot_cost:
            result = laser.fire()
