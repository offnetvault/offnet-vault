# Windows-supplied storage and PnP metadata only. No disk benchmark or changes.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
if ($env:VAULT_VOLUME -cnotmatch '^[A-Z]$') { throw 'Invalid volume' }
$disks = @(Get-Partition -DriveLetter $env:VAULT_VOLUME | Get-Disk)
if ($disks.Count -ne 1) { throw 'No single physical drive' }
$disk = $disks[0]
$info = @{bus=[string]$disk.BusType;health=[string]$disk.HealthStatus;model=[string]$disk.FriendlyName}
if ($info.bus -eq 'USB') {
    try {
        $id=(Get-CimInstance Win32_DiskDrive -Filter ('Index='+[int]$disk.Number)).PNPDeviceID
        for ($i=0;$i -lt 8 -and $id;$i++) {
            $parent=(Get-PnpDeviceProperty -InstanceId $id -KeyName 'DEVPKEY_Device_Parent').Data
            $device=[regex]::Match($id,'(?i)^USB\\VID_([0-9A-F]{4})&PID_([0-9A-F]{4})')
            if ($device.Success -and $id -notmatch '&MI_' -and $parent -match '^USB\\') {
                $addr=(Get-PnpDeviceProperty -InstanceId $id -KeyName 'DEVPKEY_Device_Address').Data
                if ($addr -ge 1 -and $addr -le 255) {
                    $info.port=[int]$addr
                    $info.parent=$parent
                    $info.vendor=[Convert]::ToInt32($device.Groups[1].Value,16)
                    $info.product=[Convert]::ToInt32($device.Groups[2].Value,16)
                }
                break
            }
            $id=$parent
        }
    } catch { }
}
$info | ConvertTo-Json -Compress
