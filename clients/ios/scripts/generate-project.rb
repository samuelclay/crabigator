#!/usr/bin/env ruby
require 'xcodeproj'
require 'fileutils'
require 'digest'

# Flip to true after Apple approves `com.apple.developer.usernotifications.filtering`
# for `com.newsblur.crabigator.NotificationService`, then re-run this script.
ENABLE_NOTIFICATION_FILTERING = false

# Number objects in creation order instead of at random, so running this
# script again produces the same project file.
class Xcodeproj::Project
  def generate_available_uuid_list(count = 100)
    @uuid_seed ||= 0
    new_uuids = (0..count).map { Digest::MD5.hexdigest("crabigator-#{@uuid_seed += 1}")[0, 24].upcase }
    uniques = new_uuids - (@generated_uuids + uuids)
    @generated_uuids += uniques
    @available_uuids += uniques
  end
end
root = File.expand_path('..', __dir__)
project = Xcodeproj::Project.new(File.join(root, 'Crabigator.xcodeproj'))
app = project.new_target(:application, 'Crabigator', :ios, '17.0')
extension = project.new_target(:app_extension, 'NotificationService', :ios, '17.0')
tests = project.new_target(:unit_test_bundle, 'CrabigatorTests', :ios, '17.0')
ui_tests = project.new_target(:ui_test_bundle, 'CrabigatorUITests', :ios, '17.0')
shared = Dir[File.join(root, 'Crabigator/Shared/*.swift')]
apply_base = lambda do |target|
  target.build_configurations.each do |config|
    config.build_settings.merge!({
      'SWIFT_VERSION' => '5.0', 'TARGETED_DEVICE_FAMILY' => '1,2,6',
      'SUPPORTS_MACCATALYST' => 'YES',
      'SUPPORTS_MAC_DESIGNED_FOR_IPHONE_IPAD' => 'NO',
      'DERIVE_MACCATALYST_PRODUCT_BUNDLE_IDENTIFIER' => 'NO',
      'DEVELOPMENT_TEAM' => 'HR7P97SD72', 'CODE_SIGN_STYLE' => 'Automatic',
      'IPHONEOS_DEPLOYMENT_TARGET' => '17.0',
      'IPHONEOS_DEPLOYMENT_TARGET[sdk=macosx*]' => '18.0',
      'MACOSX_DEPLOYMENT_TARGET' => '15.0',
      'CURRENT_PROJECT_VERSION' => '7',
      'MARKETING_VERSION' => '1.3', 'GENERATE_INFOPLIST_FILE' => 'NO',
      'ENABLE_USER_SCRIPT_SANDBOXING' => 'YES', 'SWIFT_EMIT_LOC_STRINGS' => 'YES',
      'ASSETCATALOG_COMPILER_APPICON_NAME' => target == app ? 'AppIcon' : '',
      'SWIFT_OPTIMIZATION_LEVEL' => config.name == 'Debug' ? '-Onone' : '-O',
      'SWIFT_ACTIVE_COMPILATION_CONDITIONS' => [
        (config.name == 'Debug' ? 'DEBUG' : nil),
        (ENABLE_NOTIFICATION_FILTERING ? 'CRABIGATOR_NOTIFICATION_FILTERING' : nil),
      ].compact.join(' '),
    })
  end
end
[app, extension, tests, ui_tests].each(&apply_base)
sources = Dir[File.join(root, 'Crabigator/**/*.swift')]
references = {}
(sources + Dir[File.join(root, 'NotificationService/*.swift')] + Dir[File.join(root, 'Tests/*.swift')] + Dir[File.join(root, 'UITests/*.swift')]).each do |file|
  path = file.delete_prefix(root + '/')
  references[file] = project.main_group.new_file(path)
end
app.add_file_references(sources.map { |f| references[f] })
extension.add_file_references((shared + Dir[File.join(root, 'NotificationService/*.swift')]).map { |f| references[f] })
tests.add_file_references(Dir[File.join(root, 'Tests/*.swift')].map { |f| references[f] })
ui_tests.add_file_references(Dir[File.join(root, 'UITests/*.swift')].map { |f| references[f] })
Dir[File.join(root, 'Crabigator/Resources/*')].each do |file|
  next if File.basename(file) == 'Info.plist'
  ref = project.main_group.new_file(file.delete_prefix(root + '/'))
  app.resources_build_phase.add_file_reference(ref)
end
# The flow scenes (crates/flow-render): a build step compiles the Rust static
# library for the platform being built, before Swift compiles against it through
# FlowRender/module.modulemap. The step reads and writes outside the build folder.
flow = app.new_shell_script_build_phase('Build flow scenes')
flow.shell_script = <<~'SH'
  platform="$PLATFORM_NAME"
  [ "${IS_MACCATALYST:-NO}" = YES ] && platform=maccatalyst
  "$SRCROOT/../../crates/flow-render/build.sh" apple "$platform" $ARCHS
SH
flow.always_out_of_date = '1'
app.build_phases.delete(flow)
app.build_phases.unshift(flow)
[app, tests].each do |t|
  t.build_configurations.each do |c|
    c.build_settings['SWIFT_INCLUDE_PATHS'] = '$(SRCROOT)/FlowRender'
    c.build_settings['LIBRARY_SEARCH_PATHS'] = '$(SRCROOT)/../../crates/flow-render/target/apple/$(PLATFORM_NAME)'
    c.build_settings['LIBRARY_SEARCH_PATHS[sdk=macosx*]'] = '$(SRCROOT)/../../crates/flow-render/target/apple/maccatalyst'
  end
end
app.build_configurations.each { |c| c.build_settings['ENABLE_USER_SCRIPT_SANDBOXING'] = 'NO' }
app.build_configurations.each do |c|
  c.build_settings['PRODUCT_BUNDLE_IDENTIFIER'] = 'com.newsblur.crabigator'
  c.build_settings['INFOPLIST_FILE'] = 'Crabigator/Resources/Info.plist'
  c.build_settings['INFOPLIST_PREPROCESS'] = 'YES'
  c.build_settings['INFOPLIST_PREPROCESSOR_DEFINITIONS[sdk=macosx*]'] = 'CRABIGATOR_MAC=1'
  c.build_settings['CODE_SIGN_ENTITLEMENTS'] = 'Crabigator/Crabigator.entitlements'
  c.build_settings['CODE_SIGN_ENTITLEMENTS[sdk=macosx*]'] = 'Crabigator/Crabigator.mac.entitlements'
end
[tests, ui_tests].each do |t|
  t.add_dependency(app)
  t.build_configurations.each do |c|
    c.build_settings['PRODUCT_BUNDLE_IDENTIFIER'] = "com.newsblur.crabigator.#{t.name}"
    c.build_settings['GENERATE_INFOPLIST_FILE'] = 'YES'
    c.build_settings['TEST_TARGET_NAME'] = 'Crabigator'
    if t == tests
      c.build_settings['TEST_HOST'] = '$(BUILT_PRODUCTS_DIR)/Crabigator.app/$(BUNDLE_EXECUTABLE_FOLDER_PATH)/Crabigator'
      c.build_settings['BUNDLE_LOADER'] = '$(TEST_HOST)'
    end
  end
end
app.add_dependency(extension)
phase = app.new_copy_files_build_phase('Embed App Extensions')
phase.dst_subfolder_spec = '13'
phase.add_file_reference(extension.product_reference).settings = { 'ATTRIBUTES' => ['RemoveHeadersOnCopy'] }
# The expanded notification view. It draws with the app's theme colors.
content = project.new_target(:app_extension, 'NotificationContentExtension', :ios, '17.0')
apply_base.call(content)
content_files = Dir[File.join(root, 'NotificationContentExtension/*.swift')]
content_files.each { |file| references[file] = project.main_group.new_file(file.delete_prefix(root + '/')) }
theme = %w[Crabigator/Views/Theme.swift Crabigator/Terminal/TerminalText.swift].map { |f| File.join(root, f) }
content.add_file_references((shared + theme + content_files).map { |f| references[f] })
# iOS looks up the extension's context class here at launch; nothing in the code links it on its own.
content.add_system_framework('UserNotificationsUI')
[extension, content].each do |t|
  t.resources_build_phase.add_file_reference(project.main_group.new_file("#{t.name}/PrivacyInfo.xcprivacy"))
  t.build_configurations.each do |c|
    c.build_settings['PRODUCT_BUNDLE_IDENTIFIER'] = "com.newsblur.crabigator.#{t.name}"
    c.build_settings['INFOPLIST_FILE'] = "#{t.name}/Info.plist"
    c.build_settings['CODE_SIGN_ENTITLEMENTS'] = "#{t.name}/#{t.name}.entitlements"
    c.build_settings['CODE_SIGN_ENTITLEMENTS[sdk=macosx*]'] = "#{t.name}/#{t.name}.mac.entitlements"
    c.build_settings['APPLICATION_EXTENSION_API_ONLY'] = 'YES'
    c.build_settings['SKIP_INSTALL'] = 'YES'
  end
end
app.add_dependency(content)
phase.add_file_reference(content.product_reference).settings = { 'ATTRIBUTES' => ['RemoveHeadersOnCopy'] }
%w[NotificationService/NotificationService.entitlements NotificationService/NotificationService.mac.entitlements].each do |rel|
  path = File.join(root, rel)
  next unless File.exist?(path)
  text = File.read(path)
  entry = "\t<key>com.apple.developer.usernotifications.filtering</key>\n\t<true/>\n"
  updated = if ENABLE_NOTIFICATION_FILTERING
    text.include?('com.apple.developer.usernotifications.filtering') ? text : text.sub("</dict>", "#{entry}</dict>")
  else
    text.gsub(/\t<key>com\.apple\.developer\.usernotifications\.filtering<\/key>\n\t<true\/>\n/, '')
  end
  File.write(path, updated) if updated != text
end
project.root_object.attributes['TargetAttributes'] = { app.uuid => {'SystemCapabilities' => {'com.apple.Push' => {'enabled' => 1}, 'com.apple.ApplicationGroups.iOS' => {'enabled' => 1}}} }
project.save
scheme = Xcodeproj::XCScheme.new
scheme.add_build_target(app)
scheme.add_test_target(tests)
scheme.add_test_target(ui_tests)
scheme.set_launch_target(app)
scheme.save_as(project.path, 'Crabigator', true)
puts project.path
