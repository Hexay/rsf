//! Headless in-process tests: decoded packets in, outgoing packets asserted. See `harness`.

mod animal_deaths;
mod animals;
mod arcade_host;
mod drone_rc;
mod turret_rc;
mod turret_trigger;
mod turret_weapon_order;
mod backpack_closed;
mod bear_trap;
mod ballista;
mod ballista_collider;
mod ballista_fire;
mod ballista_fixture;
mod ballista_load;
mod ballista_mortar;
mod ballista_owner;
mod ballista_reload;
mod ballista_tick_pins;
#[cfg(feature = "physx")]
mod balloon_colliders;
#[cfg(feature = "physx")]
mod balloon_flight;
#[cfg(feature = "physx")]
mod balloon_rest;
#[cfg(feature = "physx")]
mod boarding_rules;
mod boat_aboard;
mod boat_block;
mod boat_damage;
mod boat_drive;
mod boat_deploy;
mod boat_edit;
mod boat_finished;
mod boat_fixture;
mod boat_netting;
mod boat_parts;
#[cfg(feature = "physx")]
mod boat_push;
#[cfg(feature = "physx")]
mod boat_release;
mod boat_wheel;
mod building;
mod accessories;
mod easter_basket;
mod caboose_wires;
mod car_admin_parts;
mod car_attach;
mod car_body;
mod car_detach;
mod car_fall;
mod car_lock_rpcs;
mod loopback;
mod rcon;
mod building_deploy;
mod building_fixture;
mod community_uid;
mod construct;
mod building_physics_fixture;
mod building_harness;
mod building_vanilla;
mod building_volume;
mod admin_cmds;
mod admin_entities;
mod admin_give;
mod broken_item;
mod antihack_admin;
mod auth_steam;
mod bag_teams;
mod base_bag;
mod base_box;
mod deposit_slots;
mod base_door;
mod everyday;
mod flame_step;
mod pose_sync;
mod gesture_rps;
mod gesture_door;
mod gestures;
mod ghost_ship_parts;
mod taxi;
mod base_door_groups;
mod base_fixture;
mod base_harness;
mod base_key;
mod base_lock;
mod used_up_items;
mod base_loot_items;
mod loot_refused;
mod sharks;
mod shop_front_moves;
mod shop_front_players;
mod simple_upgrade;
mod pattern_firework;
mod confetti_cannon;
mod paintball_color;
mod base_oven;
mod blueprints;
mod benches;
mod benches_moves;
mod benches_real;
mod benches_recycler;
mod benches_bonus;
mod benches_upgrades;
mod benches_upgrade_effects;
mod blueprints_bench;
mod children;
mod coaling_shunt;
mod coaling_tower;
mod craft;
mod craft_bench;
mod craft_data;
mod craft_fixture;
mod craft_queue;
mod chat_say;
mod clans;
mod fog;
mod free_clock;
mod killed_invokes;
mod corpse_rejoin;
mod damage;
mod damage_fixture;
mod damage_structure;
mod drop_despawn;
mod drop_invokes;
mod drop_loot;
mod drop_looted;
mod drop_noise;
mod death_marker;
mod elevator_static;
mod car_lift;
mod car_lift_car;
mod car_lift_rpcs;
mod car_modules_move;
mod camper_loot;
mod seat_choice;
mod horse_claim;
mod horse_corpse;
#[cfg(feature = "physx")]
mod horse_food;
mod horse_hitch;
mod horse_lead;
mod horse_meal;
mod horse_stamina;
mod horse_store;
mod locker_equip;
mod sight_parent;
mod sight_walls;
mod decay;
mod decay_cursor;
mod deck_corpses;
mod deck_drops;
mod detonator_save;
mod director;
mod disconnect;
mod dive_buoys;
mod map_prefabs;
mod map_scene;
mod shore_map;
mod cargo_map;
mod siding_fill;
mod siding_vanilla;
mod train_map;
mod fill_cost;
mod npc_scene_navmesh;
mod mugshots;
mod server_emoji;
mod nested_colliders;
mod nested_saves;
mod net_ids;
mod notify;
mod npc_loaded;
mod npc_pinned_spawn;
mod npc_player_data;
mod npc_points;
mod npc_door_navmesh;
mod npc_dwelling_restart;
mod npc_ship_navmesh;
mod npc_dungeon_navmesh;
#[cfg(feature = "physx")]
mod npc_sci2_fight;
#[cfg(feature = "physx")]
mod npc_sci2_hide;
#[cfg(feature = "physx")]
mod npc_sci2_order;
mod npc_sci2_patrol;
mod npc_sci2_queue;
#[cfg(feature = "physx")]
mod npc_sci2_flank;
#[cfg(feature = "physx")]
mod npc_sci2_grenade;
#[cfg(feature = "physx")]
mod npc_sci2_hearing;
#[cfg(feature = "physx")]
mod npc_sci2_heavy;
#[cfg(feature = "physx")]
mod npc_sci2_rush;
#[cfg(feature = "physx")]
mod npc_sci2_search;
mod npc_near;
#[cfg(feature = "physx")]
mod npc_safe_zone;
#[cfg(feature = "physx")]
mod npc_targets;
#[cfg(feature = "physx")]
mod npc_targets_mixed;
#[cfg(feature = "physx")]
mod npc_throw;
mod npcs;
mod explosive_fall;
mod explosive_water;
mod explosives;
mod farm_draws;
mod rack_swap;
mod fish_mount;
mod media_held;
mod parent_removed;
mod loot_freeable;
mod prefab_flags;
mod coop_hatch;
mod parachute_deploy;
mod parachute_flight;
mod parachute_landing;
mod fresh_messages;
mod fuzz;
mod gather;
mod gather_tools;
mod ground_watch;
mod burst_mod;
mod compound_bow;
mod gun_mods;
mod gun_mods_effect;
mod guns;
mod guns_fixture;
mod hammer;
mod kill_regroup;
mod lab_wakes;
mod ladder_count;
mod skin_fixture;
mod vine;
mod vine_stump;
mod vine_swing;
mod wagon_crates;
mod wagon_loot;
mod wall_skin;
mod wallpaper;
mod hammer_vanilla;
mod astar_vanilla;
mod repair_vanilla;
mod handshake;
mod harness;
mod fishing;
mod fishing_catch;
mod fishing_fight;
mod fishing_overfished;
mod floating_city_links;
mod floating_city_shops;
mod boomerang;
mod held_tools;
mod heat_triggers;
mod holster;
mod sail;
mod sash;
mod idle_timers;
mod impact_effect_draws;
mod impact_effect_water;
mod instant_camera;
mod inventory;
mod inventory_split;
mod item_actions;
mod item_cmd_opened;
mod item_menu;
mod item_reach;
mod item_volume;
mod pickup_rules;
mod pickup_swap;
mod pickup_timer;
mod leave_moving;
mod late_animals;
mod life_stats;
mod lift;
mod lights;
mod liquids;
mod livestock;
mod livestock_day;
mod livestock_feed;
mod livestock_home;
mod livestock_live;
mod livestock_needs;
mod navmesh_bake;
mod animal_swim;
mod animal_swim_track;
mod water_factor;
mod animal_croc;
mod animal_croc_prey;
mod livestock_timers;
mod invoke_effects;
mod junk_pile_effects;
mod junk_pile_misplaced;
mod vehicle_decay_effects;
mod scheduled_death_effects;
mod safe_zone_harm;
mod safe_zone_loot;
mod safe_zone_rules;
mod train_couple;
mod train_platform;
mod train_sync;
mod train_space;
mod train_drive;
mod train_hurt;
#[cfg(feature = "physx")]
mod train_crash;
mod train_yard;
mod loot_container_io;
mod items;
mod item_merge;
mod item_physics;
mod item_physics_hunt;
mod item_physics_vanilla;
mod physics_first;
mod io_world;
mod io_command_block;
mod io_hbhf_config;
mod io_water_well;
mod digit_lock;
mod darts;
mod chandelier;
mod portal_use;
mod prisoner_hood;
mod restrained;
mod force_mount;
mod mount_checks;
mod map_images;
mod io_hopper;
mod event_world;
mod event_world_compare;
mod npc_world;
mod npc_world_sci2;
mod player_water;
#[cfg(feature = "physx")]
mod physx_arrow;
#[cfg(feature = "physx")]
mod physx_bike_rest;
#[cfg(feature = "physx")]
mod physx_crash;
#[cfg(feature = "physx")]
mod physx_crash_others;
#[cfg(feature = "physx")]
mod boat_afloat;
#[cfg(feature = "physx")]
mod kayak_afloat;
#[cfg(feature = "physx")]
mod physx_snowmobile;
#[cfg(feature = "physx")]
mod physx_statics;
#[cfg(feature = "physx")]
mod physx_one_step;
#[cfg(feature = "physx")]
mod physx_one_step_balloon;
#[cfg(feature = "physx")]
mod physx_one_step_boat;
#[cfg(feature = "physx")]
mod physx_one_step_dpv;
#[cfg(feature = "physx")]
mod physx_one_step_horse;
#[cfg(feature = "physx")]
mod physx_one_step_record;
#[cfg(feature = "physx")]
mod physx_one_step_sub;
#[cfg(feature = "physx")]
mod physx_one_step_wheels;
#[cfg(feature = "physx")]
mod physx_pair;
#[cfg(feature = "physx")]
mod physx_horse;
#[cfg(feature = "physx")]
mod physx_tow;
#[cfg(feature = "physx")]
mod physx_horse_harm;
#[cfg(feature = "physx")]
mod physx_boats;
#[cfg(feature = "physx")]
mod physx_drops;
#[cfg(feature = "physx")]
mod physx_floor;
#[cfg(feature = "physx")]
mod physx_mlrs;
#[cfg(feature = "physx")]
mod physx_nested;
#[cfg(feature = "physx")]
mod physx_player_boat;
#[cfg(feature = "physx")]
mod physx_player_boat_drive;
#[cfg(feature = "physx")]
mod physx_player_boat_junk;
#[cfg(feature = "physx")]
mod physx_player_boat_mass;
#[cfg(feature = "physx")]
mod fishing_water;
mod frame_times;
#[cfg(feature = "physx")]
mod freed_crate;
#[cfg(feature = "physx")]
mod physx_crane;
#[cfg(feature = "physx")]
mod physx_push;
#[cfg(feature = "physx")]
mod physx_heli;
#[cfg(feature = "physx")]
mod physx_heli_crash;
#[cfg(feature = "physx")]
mod physx_ride_updates;
#[cfg(feature = "physx")]
mod physx_rides;
#[cfg(feature = "physx")]
mod physx_sidecar;
#[cfg(feature = "physx")]
mod physx_thrown;
#[cfg(feature = "physx")]
mod physx_siege;
#[cfg(feature = "physx")]
mod physx_siege_tower;
#[cfg(feature = "physx")]
mod physx_catapult;
mod catapult_arm;
mod catapult_water;
#[cfg(feature = "physx")]
mod physx_ram;
#[cfg(feature = "physx")]
mod physx_car_lift;
#[cfg(feature = "physx")]
mod physx_car_stuck;
#[cfg(feature = "physx")]
mod loaded_bodies;
mod mover_colliders;
mod player_world;
mod event_world_cases;
mod sentry_aim;
mod sentry_live;
mod jungle_loadout;
mod seated_hits;
mod vehicle_melee;
mod vehicle_push;
mod vehicle_updates;
mod vehicle_world;
mod io_wire;
mod join;
mod map_markers;
mod marketplace;
mod marketplace_errand;
mod marketplace_flight;
mod marketplace_real;
mod marketplace_spawn;
mod marketplace_viewers;
mod removals;
mod rentable_break_in;
mod rentable_close;
mod flag_colliders;
mod rentable_colliders;
mod rentable_handover;
mod rentable_machine;
mod rentable_powergrid;
mod rentable_shop;
mod user_cmds;
mod medical;
mod metabolism;
mod metabolism_fixture;
mod metabolism_modifiers;
mod model_state;
mod mount_pins;
mod move_refusals;
mod track_step;
mod movement;
mod demo_snapshot;
mod parenting;
mod occlusion;
mod monument_blocker_hits;
mod persist;
mod persist_aboard;
mod persist_background;
mod persist_loaded;
mod pings;
mod pinned_point_effect;
mod pinned_views;
mod persist_vanilla;
mod pins;
mod plugin_moves;
mod plugins;
#[cfg(feature = "physx")]
mod pool_vehicles;
mod privilege;
mod privilege_fixture;
mod quarry;
mod base_oven_electric;
mod quarry_vanilla;
mod survey_vanilla;
mod query;
mod restart_hooks;
mod restart_property;
mod rpc;
mod rpc_errors;
mod saved;
mod lock_code_secrets;
mod disk_only_fields;
mod dropped_contents;
mod worn_contents;
mod fuse_box_message;
mod fuse_box_real;
mod scene_files;
mod scientist2_corpse;
mod heavy_loot;
mod schedule;
#[cfg(feature = "physx")]
mod scooter_drive;
#[cfg(feature = "physx")]
mod scooter_mount;
mod sculpture;
mod sculpture_carved;
mod sculpture_commands;
mod sculpture_solid;
mod seats_saved;
mod server_projectile;
mod shield;
mod missions_acquire;
mod missions_box;
mod missions_fisherman;
mod missions_fixture;
mod player_states_path;
mod shopkeeper_wave;
mod vending_refill;
mod vending_refresh;
mod sleeper;
mod slot_machine;
mod snowball_gun;
mod blackjack;
mod cancelled_invokes;
mod card_seats;
mod card_table;
mod camper_beds;
mod torch_holder;
mod pumpkin_paint;
mod signs_carried;
mod signs_loaded;
mod cassettes;
mod cassettes_taken;
mod mobile_phones;
mod split_entities;
mod painted_item;
mod push_trigger;
mod population_balloon;
mod puzzle_save;
mod spawn;
mod spawn_data;
mod stability;
mod stability_timing;
mod stability_vanilla;
mod stall;
#[cfg(unix)]
mod stop_signal;
#[cfg(feature = "physx")]
mod submarine_drive;
#[cfg(feature = "physx")]
mod submarine_kill;
mod teams;
mod throw_spin;
mod tick_delta_time;
mod contacts_send;
mod contacts_limit;
mod conveyor_rpcs;
mod deploy_slot;
mod mailbox_visitor;
mod real_reads;
mod users_cfg;
mod vanilla_world;
mod visibility;
mod voice;
#[cfg(feature = "physx")]
mod water_above_sea;
mod water_volumes_kept;
mod weapons;
mod weapons_fixture;
mod wound_pins;
mod wolf_invokes;
mod world;
mod world_loot;
mod worn_items;
mod zipline;
