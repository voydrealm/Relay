use std::{
    collections::{HashMap, HashSet},
    ffi::CStr,
    sync::Mutex,
};
#[repr(C)]
#[derive(Clone, Copy)]
struct Item {
    name: *const i8,
    status: u32,
    value: f64,
}
#[link(name = "pdh")]
extern "system" {
    fn PdhOpenQueryA(source: *const i8, user: usize, q: *mut usize) -> u32;
    fn PdhAddEnglishCounterA(q: usize, path: *const i8, user: usize, c: *mut usize) -> u32;
    fn PdhCollectQueryData(q: usize) -> u32;
    fn PdhGetFormattedCounterArrayA(
        c: usize,
        format: u32,
        size: *mut u32,
        count: *mut u32,
        data: *mut Item,
    ) -> u32;
    fn PdhCloseQuery(q: usize) -> u32;
}
#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> usize;
    fn QueryFullProcessImageNameW(h: usize, flags: u32, path: *mut u16, size: *mut u32) -> i32;
    fn CloseHandle(h: usize) -> i32;
}
fn flm(pid: u32) -> bool {
    let mut path = [0u16; 1024];
    let mut n = 1024;
    // Limited query access only. No process memory or command lines are read.
    unsafe {
        let h = OpenProcess(0x1000, 0, pid);
        if h == 0 {
            return false;
        }
        let ok = QueryFullProcessImageNameW(h, 0, path.as_mut_ptr(), &mut n);
        CloseHandle(h);
        ok != 0
            && String::from_utf16_lossy(&path[..n as usize])
                .to_lowercase()
                .ends_with("\\flm.exe")
    }
}
#[derive(Default)]
struct Query {
    q: usize,
    c: usize,
}
impl Drop for Query {
    fn drop(&mut self) {
        if self.q != 0 {
            unsafe {
                PdhCloseQuery(self.q);
            }
        }
    }
}
pub fn sample() -> (Option<f64>, Option<f64>) {
    static QUERY: Mutex<Query> = Mutex::new(Query { q: 0, c: 0 });
    let mut query = QUERY.lock().unwrap();
    let missing = (None, None);
    // PDH returns an array followed by its own null-terminated instance names.
    // Keep aligned backing storage alive until all names have been copied.
    unsafe {
        if query.q == 0 {
            if PdhOpenQueryA(std::ptr::null(), 0, &mut query.q) != 0 {
                return missing;
            }
            if PdhAddEnglishCounterA(
                query.q,
                c"\\GPU Engine(*)\\Utilization Percentage".as_ptr(),
                0,
                &mut query.c,
            ) != 0
            {
                *query = Query::default();
                return missing;
            }
            PdhCollectQueryData(query.q);
            return missing;
        }
        if PdhCollectQueryData(query.q) != 0 {
            return missing;
        }
        let (mut bytes, mut count) = (0, 0);
        PdhGetFormattedCounterArrayA(query.c, 0x200, &mut bytes, &mut count, std::ptr::null_mut());
        if bytes == 0 {
            return missing;
        }
        let mut buf = vec![0u64; (bytes as usize).div_ceil(8)];
        let ptr = buf.as_mut_ptr().cast::<Item>();
        if PdhGetFormattedCounterArrayA(query.c, 0x200, &mut bytes, &mut count, ptr) != 0 {
            return missing;
        }
        let mut rows = Vec::new();
        for item in std::slice::from_raw_parts(ptr, count as usize) {
            if item.status <= 1 && !item.name.is_null() {
                rows.push((
                    CStr::from_ptr(item.name).to_string_lossy().to_lowercase(),
                    item.value,
                ))
            }
        }
        aggregate(&rows, flm)
    }
}
fn aggregate(rows: &[(String, f64)], is_flm: impl Fn(u32) -> bool) -> (Option<f64>, Option<f64>) {
    let mut gpu = HashSet::new();
    let mut npu = HashSet::new();
    let mut sums = HashMap::new();
    for (name, value) in rows {
        let Some((pid, engine)) = name.split_once("_luid_") else {
            continue;
        };
        let Some((adapter, _)) = engine.split_once("_eng_") else {
            continue;
        };
        if engine.contains("_engtype_3d") {
            gpu.insert(adapter);
        }
        if engine.ends_with("_engtype_compute")
            && !npu.contains(adapter)
            && pid.trim_start_matches("pid_").parse().is_ok_and(&is_flm)
        {
            npu.insert(adapter);
        }
        *sums.entry((adapter, engine)).or_insert(0.0) += value;
    }
    let peak = |devices: &HashSet<&str>, exclude: bool| {
        sums.iter()
            .filter(|((id, _), _)| devices.contains(id) && (!exclude || !gpu.contains(id)))
            .map(|(_, v)| v.clamp(0., 100.))
            .reduce(f64::max)
    };
    (peak(&gpu, false), peak(&npu, true))
}
#[test]
fn engines() {
    let rows = [
        ("pid_1_luid_a_eng_0_engtype_3d".into(), 10.),
        ("pid_2_luid_a_eng_0_engtype_3d".into(), 25.),
        ("pid_3_luid_b_eng_0_engtype_compute".into(), 60.),
    ];
    assert_eq!(aggregate(&rows, |pid| pid == 3), (Some(35.), Some(60.)));
    assert_eq!(aggregate(&rows, |_| false), (Some(35.), None));
    sample();
    std::thread::sleep(std::time::Duration::from_millis(700));
    println!("Device sample {:?}", sample());
}
