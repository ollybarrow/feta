# Engineering simulations

The `physics` group accepts explicit model data and solves it locally on the CPU. No active scene or external solver is required. Choose a representation that fits the question. For example, a truss represents long, straight bars carrying axial force. Use [beam checks](structural-tools.md) for a slender beam under transverse load and [motion checks](motion.md) for sampled assembly clearances.

| Tool | Model | Numerical check |
| --- | --- | --- |
| `simulate_fea` | Planar pin-jointed truss, 2–96 nodes and 1–512 bars | Maximum force imbalance on free degrees of freedom |
| `simulate_thermal` | Steady thermal network, 2–128 nodes and 1–512 resistances | Maximum heat imbalance at free nodes |
| `simulate_fluid` | Steady incompressible pipe network, 2–64 nodes and 1–128 pipes | Maximum net flow imbalance at free nodes |
| `simulate_dynamics` | Single rigid arm with a revolute joint, 2–1,025 output samples | Maximum energy imbalance during integration |

Each line below runs independently in `feta serve`. For [MCP](agent-interfaces.md#mcp), use `op` as the operation name and `args` as its arguments. Use `discover_tools` with a tool name for its full input schema, bounds and example. Each tool accepts an optional `ifRevision` guard and leaves the scene and undo history unchanged.

A result with `pass: true` satisfies the supplied limits and the solver's built-in model checks. Inspect the returned assumptions and the numerical residual before using a result. Omitted limits remain unchecked. Treat the output as a preliminary estimate and verify the model against measurements before making a production decision. Invalid connectivity, singular systems and failed convergence return a tool error.

## Planar truss

The following three-bar frame has a pin at the left support and a horizontal roller at the right. Apply 200 N downward at the top joint.

```jsonl
{"op":"simulate_fea","args":{"nodes":[{"xyMm":[0,0],"fixed":[true,true]},{"xyMm":[200,0],"fixed":[false,true]},{"xyMm":[100,100],"loadN":[0,-200]}],"elements":[{"a":0,"b":1,"areaMm2":10,"youngsModulusMpa":70000},{"a":0,"b":2,"areaMm2":10,"youngsModulusMpa":70000},{"a":1,"b":2,"areaMm2":10,"youngsModulusMpa":70000}],"maxDisplacementMm":0.1,"allowableStressMpa":50}}
```

The supports each supply 100 N vertically. The bottom bar carries +100 N of tension, and each diagonal carries about −141.4 N of compression. The maximum displacement magnitude is about 0.05653 mm. Changing `allowableStressMpa` to 12 makes the check fail because the largest absolute axial stress is about 14.14 MPa.

- `xyMm`, `fixed` and `loadN` have X and Y components in that order. A true fixity constrains displacement along that axis to zero. Unspecified nodes are free and unloaded.
- `a` and `b` are distinct zero-based indices into `nodes`. Each element uses its own cross-sectional area in mm² and Young's modulus in MPa. Use consistent material properties and an allowable stress that already accounts for the desired safety margin.
- The solver assembles a linear axial stiffness of *EA/L* along each bar direction and solves for free displacements with a scaled Cholesky factorization. Output nodes and elements retain input order. `reactionN` includes any applied load at that support. `strainEnergyNmm` is the total stored elastic energy in N·mm.
- `maxRelativeDisplacement` is the largest ratio of relative end motion magnitude to original bar length. Above 1% the small-motion screen fails. Compression still requires a separate buckling check. This model excludes bending, joint compliance, yield and fatigue.

## Thermal network

A board dissipates 3 W and carries a component dissipating 5 W. Model the board-to-ambient path as 2 K/W and the component-to-board path as 3 K/W.

```jsonl
{"op":"simulate_thermal","args":{"nodes":[{"fixedC":25},{"powerW":3},{"powerW":5}],"links":[{"a":1,"b":0,"resistanceKPerW":2},{"a":2,"b":1,"resistanceKPerW":3}],"maxTemperatureC":65}}
```

All 8 W pass from the board to ambient. The board reaches 41 °C and the component reaches 56 °C. The ambient node reports `boundarySupplyW` of −8 W, meaning the reservoir absorbs heat.

Positive `powerW` heats a node. An empty node has zero applied heat. Give each connected group at least one fixed-temperature reservoir with `fixedC`. Link endpoints use zero-based indices. Positive `heatFlowW` runs from `a` to `b`, equal to the signed temperature difference divided by resistance. `maxTemperatureC` checks the hottest node including reservoirs. Resistances are constant, with any convection or contact losses included by the caller. The model excludes transients and radiative exchange.

## Pipe network

Feed 2 mL/s of a water-like fluid through two identical 0.5 m pipe segments. The outlet is at zero gauge pressure.

```jsonl
{"op":"simulate_fluid","args":{"nodes":[{"pressurePa":0},{"sourceMlS":2},{}],"pipes":[{"a":1,"b":2,"lengthMm":500,"diameterMm":4},{"a":2,"b":0,"lengthMm":500,"diameterMm":4}],"densityKgM3":1000,"viscosityPaS":0.001,"maxVelocityMS":1}}
```

Each pipe carries 2 mL/s at approximately 0.159 m/s and Reynolds number 637. Each segment drops about 159 Pa. The inlet therefore needs about 318 Pa above the outlet. Changing the diameter or adding another path makes the solver recalculate the pressure field and flow distribution.

- Positive `sourceMlS` injects fluid and negative values withdraw it. An empty node has zero injection. Supply a fixed `pressurePa` in every connected group. A reservoir reports `boundarySupplyMlS` in addition to its explicit injection. Positive `flowMlS`, `velocityMS` and `pressureDropPa` point from node index `a` toward `b`.
- Use internal diameter and length in mm, density in kg/m³ and dynamic viscosity in Pa·s. Optional `roughnessMm` is the absolute wall roughness, limited to 5% of the diameter. Optional `lossFactor` is the dimensionless sum of local losses on the pipe. Both default to zero. `maxVelocityMS` sets a limit on absolute speed in m/s.
- The solver uses Hagen–Poiseuille for Reynolds numbers up to 2,300 and the Haaland friction approximation with Darcy–Weisbach from 4,000. Smooth interpolation between them gives an estimate only. Transitional flow or Reynolds numbers above 100 million make `pass` false. `dissipationW` sums pressure drop times volumetric flow.
- The nonlinear solve applies damped Newton steps to the free nodal pressures. Ill-conditioned systems or failure to converge within 40 iterations return an error. This model assumes fully developed steady flow in level, circular pipes carrying a Newtonian liquid. Check entry effects, phase change, cavitation and real component ratings separately.

## Driven rotary mechanism

Release an arm from 30° above its downward rest position. The centre of mass lies 200 mm from the hinge. The damper removes energy at a rate proportional to angular speed squared.

```jsonl
{"op":"simulate_dynamics","args":{"massKg":1,"comRadiusMm":200,"inertiaKgM2":0.05,"initialAngleDeg":30,"dampingNmsRad":0.02,"durationS":2,"samples":21,"maxAbsAngleDeg":35}}
```

The initial acceleration is −19.6133 rad/s². Output includes both endpoints and every 0.1 s in between. Each sample gives the centre of mass in the XY plane, angle, angular velocity, angular acceleration, mechanical energy, cumulative drive work and dissipated energy.

- `inertiaKgM2` is the mass moment of inertia **about the pivot**. It must be at least mass times the squared centre-of-mass radius in metres. Positive angle swings from −Y toward +X. The default `gravityMS2` is 9.80665 m/s².
- The optional motor torque in N·m is `driveTorqueNm` plus `sineTorqueNm` × sin(2π × `driveHz` × time). Supply a nonzero sine amplitude and positive frequency together. `springNmRad` is the linear torsion coefficient with zero rest angle. `dampingNmsRad` is the viscous damping coefficient. These inputs, `initialAngleDeg` and `initialSpeedRadS` default to zero.
- Fourth-order Runge–Kutta integration subdivides output intervals to resolve natural frequency, drive, damping and rotation. The solver stops with an error if more than 100,000 internal steps would be needed. Optional `maxAbsAngleDeg` and `maxSpeedRadS` apply at internal steps as well as output samples. Peaks between steps can still be missed.
- `maxEnergyResidualJ` tracks the largest absolute difference between energy change and drive work less dissipation. Drift beyond 10 parts per million of the peak energy or work scale plus 10⁻¹² J fails the check. The model excludes hard stops, collision, elastic links and coupled joints.
