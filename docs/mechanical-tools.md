# Mechanical sizing tools

Use the `mechanics` group to check dimensions, loads and motion before building geometry. Each operation evaluates supplied numbers without requiring a scene, changing geometry or running a simulation. These are preliminary engineering estimates. Validate material data, load cases, safety margins, manufacturing limits and the applicable standards before fabrication.

For an editable four-bar assembly, [fit a crank rocker](fit-linkage.md) to a requested swing with `scene_fit_linkage`. Use `mech_four_bar` for both mathematical solutions at a single input angle.

For a gear that also acts as a crank, [fit a geared rocker](fit-geared-rocker.md). Feta solves the position of the moving stud and cuts its bore directly into the driven gear.

For gear geometry on existing pins, use [`scene_fit_gears`](fit-gears.md). Its motion ratio is the signed output speed divided by the input speed. For an external pair this is the negative reciprocal of the reduction ratio reported by `mech_spur_pair`.

## Example gearbox decision

Send the following JSON Lines to `feta serve`. In MCP use each `op` as a tool name and the contents of `args` as its arguments. Discovery by name includes a complete sample in `tool.inputSchema.examples[0]`.

```jsonl
{"op":"discover_tools","args":{"group":"mechanics"}}
{"op":"discover_tools","args":{"name":"mech_spur_pair"}}
{"op":"mech_spur_pair","args":{"moduleMm":2,"driverTeeth":20,"drivenTeeth":60,"driverRpm":900,"inputTorqueNm":5,"pressureAngleDeg":20}}
{"op":"mech_shaft_torsion","args":{"outerDiameterMm":20,"boreMm":0,"lengthMm":250,"shearModulusGPa":80,"torqueNm":15}}
```

The gears need 80 mm between centers. Ideal output is −300 rpm at a torque magnitude of 15 N·m. Applying that torque to the solid output shaft gives 9.55 MPa peak shear and 0.171° twist. Check gear tooth loads and bearing reactions separately. Convert 80 mm to 0.08 m for native scene coordinates.

## Units and validity

Names carry units. `Mm` means millimetres, `M` means metres, `Nm` means N·m, `G` on a mass means grams, `MPa` equals N/mm² and `GPa` equals 1,000 MPa. Angles use degrees, speeds use rpm or the linear units in the name. Efficiencies, friction coefficients and damping ratios are fractions. Use consistent units in the formulas below, converting torque to N·mm for stress calculations on dimensions in mm. Angles in formulas use radians.

Use positive dimensions, physically plausible properties and integer tooth, slot and component counts. The schema lists individual bounds. Calculations also reject incompatible dimensions and unsupported operating regimes such as a transitional pipe Reynolds number. A successful calculation can report interference, a released clamp or loads above an allowable.

## Power transmission

| Tool | Model and limits |
| --- | --- |
| `mech_spur_pair` | Standard unshifted external spur gears. Pitch diameter is module × teeth. Ratio is driven teeth / driver teeth. Tangential force is torque / driver pitch radius. No loss or undercut check. |
| `mech_planetary_stage` | Fixed ring with sun input. Ring teeth = sun + 2 × planet. Reduction = 1 + ring / sun. Equal phasing requires (ring + sun) divisible by planet count. Check that the tip gap is positive independently. |
| `mech_rack_pinion` | One turn translates the pitch circumference. Ideal thrust is torque / pitch radius. Positive rotation defines positive rack travel. |
| `mech_open_belt` | For center distance C and pitch radii R and r, set α = asin((R − r)/C). Pitch length is 2C cos α + π(R + r) + 2α(R − r). Uncrossed belt without idlers. |
| `mech_roller_chain` | With centers x in pitches and sprocket counts A and B, estimate 2x + (A+B)/2 + (A−B)²/(4π²x) links. Round up to even links and solve for the larger center distance root. Check tensioner travel and chain slack. |
| `mech_lead_screw` | Square thread, mean radius r, lead angle λ, friction angle φ = atan(μ). Raising torque is Fr tan(λ+φ). Lowering torque is Fr tan(φ−λ). A negative value indicates backdriving. No collar friction. |
| `mech_disc_clutch` | Uniform wear on each annular interface. Capacity is interface count × μ × clamp force × average radius. Peak pressure occurs at the inner edge. |
| `mech_parallel_key` | One rectangular key. Divide tangential force by width × engaged length for shear or half-height × engaged length for bearing. The larger required length governs. |

## Motion and mechanisms

| Tool | Model and limits |
| --- | --- |
| `mech_four_bar` | Two circle intersections give the possible coupler-to-rocker joints. At tangency both coincide. Crank pivot at (0,0), rocker pivot at (ground,0). Angles are counterclockwise from +X. No collision or full-cycle guarantee. |
| `mech_slider_crank` | Inline linkage with crank radius r and longer rod L. Position along +X is r cos θ + √(L² − r² sin² θ). Displacement and velocity are positive inward from outer dead center. |
| `mech_cycloidal_cam` | At fraction u of the rise, displacement is lift × (u − sin(2πu)/(2π)). Derivatives assume constant rotation speed. Check pressure angle and return motion separately. |
| `mech_scissor_lift` | Single X-stage with links inclined θ from horizontal. Closing the base needs load × cot θ of force by virtual work. Ideal pivots, no linkage weight. |
| `mech_wedge_lift` | Horizontal push = load × (tan(slope + upper friction angle) + base friction coefficient). Vertical guide is frictionless. Self-locking assumes the supplied friction values hold at rest. |
| `mech_linear_move` | Symmetric rest-to-rest motion. Peak speed is the smaller of the limit and √(acceleration × distance). Ramp time and distance describe one ramp. No jerk limit. |
| `mech_flywheel` | Required inertia is 2ΔE/(ωmax² − ωmin²). Uniform solid disc with inertia MR²/2. Check stresses, balance and all existing rotating inertia separately. |
| `mech_geneva_indexer` | One external driver pin. For n slots, crank radius is center distance × sin(π/n). Indexing occupies 1/2 − 1/n of the drive period. Slot radii describe the pin center. |

## Strength, connections and life

| Tool | Model and limits |
| --- | --- |
| `mech_shaft_torsion` | Circular shaft with polar moment J = π(D⁴ − d⁴)/32. Peak shear is torque magnitude × D/(2J). Signed elastic twist is TL/(GJ). No keyway concentration. |
| `mech_column_buckling` | Slender elastic rectangular column. Euler load π²EI/(KL)² uses the weaker axis. Effective length factor K is 1 for pinned ends or 2 for an ideal cantilever. Check yielding and imperfections separately. |
| `mech_compression_spring` | Round-wire spring rate Gd⁴/(8D³n) uses mean coil diameter D, wire diameter d and active turns n. Wahl factor (4C−1)/(4C−4) + 0.615/C corrects shear, with C = D/d from 4 to 12. Check coil bind separately. |
| `mech_bearing_life` | Basic L10 ball bearing rating in millions of revolutions is (dynamic rating / equivalent dynamic load)³. The rating uses 90% survival at constant conditions. Actual contamination and lubrication need separate assessment. |
| `mech_hertz_contact` | Elastic sphere on a flat. Inverse effective modulus is the sum of (1−ν²)/E for both bodies. Contact radius a = (3FR/(4E*))^(1/3). Verify a is small relative to the radius and that contact stays elastic. |
| `mech_bolted_joint` | Incremental bolt load fraction C = bolt stiffness / total stiffness before separation. The clamp releases at preload/(1−C). The bolt then carries the external load alone. Proof load ratio is proof load / current bolt load. |
| `mech_fillet_weld` | Average direct shear uses total effective weld length × leg/√2 for a 45° equal-leg weld. No eccentric load, bending or weld code factors. |
| `mech_goodman_fatigue` | Modified Goodman utilization = stress amplitude / corrected endurance limit + mean stress / ultimate strength. Factor is its reciprocal. Nonnegative mean, uniaxial cycle only. |

## Fits, fluid power and machine dynamics

| Tool | Model and limits |
| --- | --- |
| `mech_tube_pressure` | Closed thick cylindrical tube with zero external gauge pressure. Lamé axial stress is p d²/(D² − d²) with inner diameter d and outer D. Inner hoop stress is p + twice axial stress. Evaluate away from ends. |
| `mech_thermal_fit` | Scale each limit by 1 + αΔT with α converted from ppm/K. Minimum diametral clearance pairs the smallest bore with the largest shaft. Negative clearance indicates interference. Zero lies in the `transitionOrLine` category. |
| `mech_press_fit` | Solid shaft and hub in plane stress. For nominal diameter d and hub OD D, set k = (D²+d²)/(D²−d²). Pressure = (interference/d) / ((k+νhub)/Ehub + (1−νshaft)/Eshaft). Axial and torsional slip limits apply separately, with small elastic interference. |
| `mech_hydraulic_cylinder` | Net extension force = cap pressure × piston area − return pressure × annular area. Speed = inlet flow / piston area. Negative force opposes the prescribed flow. No leakage or seal losses. |
| `mech_pipe_loss` | Darcy–Weisbach straight-pipe loss f(L/D)ρv²/2. Use f = 64/Re below 2300 or the Haaland approximation from 4000 to 10⁸. Relative roughness ≤ 0.05. No fitting or entrance losses. |
| `mech_vibration_isolation` | Fixed-base spring and viscous damper under harmonic force. Natural frequency √(k/m)/(2π). At frequency ratio r and damping ratio ζ, force transmissibility is √((1+(2ζr)²)/((1−r²)²+(2ζr)²)). |
| `mech_rotor_balance` | Add two mass × eccentricity vectors and place a correction mass opposite the resultant. Counterclockwise from +X. Zero correction uses 0° by convention. Single-plane static balance only. |
| `mech_wheel_drive` | Total uphill traction = mass × (acceleration + g(sin θ + rolling coefficient × cos θ)). Grade is 100 tan θ. Split torque equally across powered wheels. Excludes drag, rotational inertia and slip. |
