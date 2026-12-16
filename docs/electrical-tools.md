# Electrical design checks

The `electrical` group has 32 read-only calculators for low-voltage electronics, PCB layout and wiring. They run locally without a model. Use `discover_tools` with `{"group":"electrical","details":true}` or request a single tool by name. The full definition includes a runnable example in `tool.inputSchema.examples[0]`.

Each calculation uses the values supplied in the call. Transfer dimensions from [wiring](wiring.md) or [electronics](electronics.md) explicitly. All inputs except `ifRevision` are required. The reported revision stays unchanged. Unit suffixes include `_ma` for mA, `_mohm` for mΩ, `_uf` for μF and `_c` for °C. Enter fractions and efficiencies as ratios, such as `0.8` for 80%. Arrays accept up to 128 entries.

## Check a 5 V power lead

A 1.5 A load has a 250 mV round-trip voltage drop budget. Allocate 200 mV to the conductors and 50 mV to the connector. Send these lines to `feta serve`. In [MCP](agent-interfaces.md), call each `op` with the contents of `args`.

```jsonl
{"op":"discover_tools","args":{"name":"electrical_wire_drop"}}
{"op":"electrical_wire_drop","args":{"awg":22,"one_way_mm":1500,"current_a":1.5,"temperature_c":40,"max_drop_mv":200}}
{"op":"electrical_wire_drop","args":{"awg":20,"one_way_mm":1500,"current_a":1.5,"temperature_c":40,"max_drop_mv":200}}
{"op":"electrical_connector_contacts","args":{"load_a":1.5,"rated_a_per_contact":3,"derating_factor":0.8,"contacts_per_polarity":1,"contact_mohm":15}}
```

At 40 °C, 22 AWG loses 257.1 mV across the two 1.5 m conductors. Its result has `pass: false` and `thinnest_awg: 20`. With 20 AWG the wire loss falls to 161.7 mV. The two mated contacts add 45 mV. The combined estimate leaves about 43 mV of margin for other losses.

Always check the individual limits and assumptions. A successful call may return a failed check or an infeasible design. Use actual component ratings, applicable electrical rules and measured performance to verify the design. These estimates omit installation-dependent effects such as conductor heating and contact ageing.

## Passive circuits and sensing

| Tool | Model and interpretation |
| --- | --- |
| `electrical_parallel_resistors` | Sum branch conductances and calculate each branch current and power in input order. |
| `electrical_loaded_divider` | Use the unloaded divider's Thévenin equivalent to predict droop with a load to ground. |
| `electrical_led_resistor` | Round up to the E24 series after including negative resistor tolerance. Supply and forward voltage must bound the operating range. Check available parts and power derating separately. |
| `electrical_current_shunt` | Compare amplified shunt drop and dissipation with full-scale voltage and power limits at maximum current. |
| `electrical_wheatstone_bridge` | Read left minus right with an ideal high-impedance input. The balance result replaces the bottom-right resistor. |
| `electrical_rc_lowpass` | Evaluate gain and phase across the capacitor from an ideal source. |
| `electrical_series_resonance` | Calculate resonance and half-power frequencies of a series RLC network. Include all series losses in the input resistance. |
| `electrical_capacitor_impedance` | Treat capacitance, ESR and ESL as frequency-independent series elements. Positive reactance indicates inductive behaviour. |

## Signal interfaces

| Tool | Model and interpretation |
| --- | --- |
| `electrical_i2c_pullup` | The sink limit sets minimum resistance. The 30–70% rise time sets maximum resistance via `t = ln(7/3) RC`. Check `feasible` before selecting parts. |
| `electrical_adc_quantization` | Ideal unipolar ADC with `2^bits` equal bins. Report the saturating floor code and bin centre minus input. |
| `electrical_adc_acquisition` | A full-scale step settles to half an LSB in `(bits + 1) ln(2)` time constants. Include source and switch resistance. |
| `electrical_amplifier_swing` | Ideal non-inverting gain with a grounded feedback divider. Check required outputs against specified swing limits. Verify bandwidth and input common mode separately. |
| `electrical_thermistor` | NTC from node to ground and fixed pull-up. Use the 25 °C nominal resistance and manufacturer beta over its specified temperature interval. |
| `electrical_pwm_filter` | Periodic steady state of a first-order RC filter driven between 0 V and the supplied high level. |
| `electrical_resistor_noise` | Open-circuit RMS Johnson noise from `√(4 k T R B)` using absolute temperature and equivalent noise bandwidth. |
| `electrical_logic_levels` | Worst-case high and low margins. Check absolute maximum input voltage separately. |

## Power and heat

| Tool | Model and interpretation |
| --- | --- |
| `electrical_hold_up` | Constant current discharges effective capacitance after an ESR step. `minimum_uf` is null if ESR consumes all voltage headroom. |
| `electrical_ldo_thermal` | Estimate junction temperature from board-specific thermal resistance, voltage drop and ground current. The estimate assumes regulation at the requested output. |
| `electrical_buck_ripple` | Ideal continuous-conduction buck converter with triangular ripple. `ccm` is null below the calculated boundary current. |
| `electrical_battery_runtime` | Divide usable energy by average battery power. Efficiency applies to the load and idle draw is additional battery-side power. |
| `electrical_rail_budget` | Sum simultaneous DC loads. Reserve a fraction of the rated current for headroom. |
| `electrical_heatsink` | Subtract junction-to-case and uniform pad resistance from the thermal budget. A nonpositive remainder means the stack needs revision. |
| `electrical_coil_step` | Linear RL current rise from zero. `pickup_ms` is null if pickup current equals or exceeds the steady current. Mechanical delays and saturation are excluded. |
| `electrical_capacitor_inrush` | Charge an empty capacitor through total series resistance. The target fraction sets charge time. Dissipated energy covers the full charge. |

## Board and harness

Copper resistance uses 0.017241 Ω mm²/m at 20 °C and a linear temperature coefficient of 0.00393/K. Specify the expected conductor temperature. Gauge calculations use nominal bare copper area. Verify ampacity, insulation and installation clearance separately.

| Tool | Model and interpretation |
| --- | --- |
| `electrical_pcb_trace` | A single rectangular trace. The width limit applies only to DC voltage drop. Account for the return path separately. |
| `electrical_via_barrel` | Uniform hollow copper cylinder with equal parallel paths. The annular ring uses the pre-plating drill diameter and worst radial offset. |
| `electrical_microstrip` | Quasi-static Hammerstad–Jensen approximation for an isolated zero-thickness trace above a reference plane. Width-to-height ratio must be 0.01–100. Verify impedance against the fabricator's stackup. |
| `electrical_length_matching` | Apply the same delay per millimetre to at least two traces. The minimum extra lengths are in input order and leave the longest trace unchanged. |
| `electrical_wire_drop` | Equal outgoing and return conductors. `thinnest_awg` is null if even AWG 0 exceeds the drop limit. |
| `electrical_bundle_fill` | Sum insulated circular areas. Area fit is a necessary condition only. Check actual packing and bend radius. |
| `electrical_connector_contacts` | One mated contact resistance per path, equal sharing within each polarity. Confirm parallel operation and derating with the manufacturer. |
| `electrical_harness_stock` | Supply final cut lengths of one wire type per assembly. Copper mass uses 8.96 g/cm³ and excludes spare stock. Purchase cost includes spare in the same currency as `cost_per_m`. |
