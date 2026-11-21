a decentralized multi-tag UWB RTLS ranging scheme and MAC simulator in
  Rust using the Bevy 0.19 game engine and egui 0.36.                                      
                                                                                           
  🌟 Key Design & Implementation Highlights                                                
                                                                                           
  1. Decentralized, Spatial-Aware MAC Ranging Scheme:                                      
      • Neighborhood Discovery: Anchors periodically broadcast sync beacons in dedicated   
      sync slots (Slot 0) or during responses. Tags continuously overhear transmissions to 
      build a local NeighborTable. If an anchor is not heard within a timeout (e.g. 350 ms),
      it is marked out of range.                                                           
      • Zero Wasted Slots: Tags claim slots in the 50-slot superframe only for anchors     
      physically in their radio range. When an anchor drops out of range, the tag          
      immediately relinquishes that slot.                                                  
      • Maximal Update Frequency: When local channel capacity is high (few neighbors), tags
      dynamically claim multiple sub-rounds per superframe, boosting their update rate from
      10 Hz up to 40 Hz. When congestion rises, tags yield extra sub-rounds to ensure fair 
      access.                                                                              
      • Overhearing & Spatial Reuse: Tags announce claimed slots in their Poll frames.     
      Other tags overhear this and mark slots occupied. Tags far apart in different cells  
      independently reuse the same slots without interference (Spatial Reuse Factor > 1.0x).
      • Collision Resolution: Overlapping packets trigger collision detection in the medium,
      causing affected tags to execute randomized backoff and reselect slots.              
  2. Strict Physical Channel & Isolated Node Logic:                                        
      • src/radio/medium.rs: The physical channel simulates RF airtime, distance-based path
      loss (Pᵣₓ = Pₜₓ - PL₀ - 10η log₁₀ d), receiver sensitivity, and overlapping packet   
      collisions. Nodes communicate only via radio frames.                                 
      • src/nodes/tag.rs & src/nodes/anchor.rs: Anchor and Tag logics are completely       
      isolated. Neither accesses world transforms or other entities' internal states.      
      • src/nodes/solver.rs: Tags compute their own 2D position using Double-Sided Two-Way 
      Ranging (DS-TWR) distance measurements and anchor coordinates received over the air  
      via linearized least squares and Gauss-Newton optimization.                          
  3. Tag Motion Modes:                                                                     
      • src/motion/mod.rs implements:                                                      
          • Random Walk: Brownian heading wander (Δθ), configurable speeds (2 to 6 m/s),   
          and boundary reflection.                                                         
          • Circular Orbit: Circular movement with randomized centers, random radii (6m to 
          25m), angular speeds, and subtle center drift to roam across anchor cells.       
          • Toggleable at runtime per tag via the UI inspector.                            
                                                                                           
  4. Bevy & egui Visualization:
      • 2D World: Visualizes anchors, anchor coverage circles, ground-truth tag positions  
      vs. multilaterated estimated positions (with error vectors), motion trails, expanding
      RF pulse ripples, active ranging laser beams, and collision bursts.
      • egui Windows:
          • Simulation Controls: Play/Pause, Step Slot, Speed multiplier (0.1x to 5.0x),   
          and Scenario presets (4-Cell Grid, Corridor, Dense Contention).
          • Superframe Slot Schedule Grid: Interactive 50-slot Gantt view showing which tag
          is using each slot, vacant slots, and highlighted SPATIAL REUSE badges.          
          • Live Metrics: Collision rates, channel utilization %, average tag update rate  
          (Hz), and localization accuracy.                                                 
          • Node Inspector: Inspect any node's internal state, neighbor table, RSSI values,
          and switch motion modes.                                                         
                                                                                           
                                                                                           
  ──────                                                                                   
  📁 Project Structure                                                                     
                                                                                           
  • Cargo.toml: Dependency configuration (bevy 0.19, bevy_egui 0.42, rand, fastrand).      
  • src/main.rs: Main application entry point and plugin orchestration.                    
  • src/radio/: Frame definitions, transceiver queues, and physical medium simulation.     
  • src/mac/: Timing parameters, neighbor discovery table, and decentralized slot          
  allocation.                                                                              
  • src/nodes/: Pure tag & anchor state machines and 2D multilateration solver.            
  • src/motion/: Tag motion models (Random Walk and Circular Orbits).                      
  • src/vis/: 2D gizmo rendering and pan/zoom camera controls.                             
  • src/ui/: egui HUD, slot grid visualizer, metrics panel, and inspector.                 
  • tests/simulator_tests.rs: Automated test suite covering neighbor timeouts, slot        
  adaptation, spatial reuse, and multilateration accuracy (6/6 passing).                   
  ──────                                                                                   
  🚀 Running the Simulator                                                                 
                                                                                           
  Inside /home/robin/code/projects/uwb/Lapocalypse3000/code/macsim:                        
                                                                                           
    # Run the interactive simulator                                                        
    cargo run                                                                              
                                                                                           
    # Run the test suite                                                                   
    cargo test                                                                             
                                                                                           
  Camera Controls in 2D View:                                                              
                                                                                           
  • Pan: Hold Middle Mouse Button or Right Mouse Button and drag, or use WASD / Arrow Keys.
  • Zoom: Scroll wheel. 